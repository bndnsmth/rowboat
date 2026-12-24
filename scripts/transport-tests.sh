#!/usr/bin/env bash
# All profiles, trust data and containers below are disposable. Requires
# cached postgres:18 and the SSH image from packaging/ssh-test.Containerfile.
set -euo pipefail
umask 077
cd "$(dirname "$0")/.."
export TMPDIR=${TMPDIR:-/tmp}
test "$(podman info --format '{{.Host.Security.Rootless}}')" = true
test "$(podman image inspect --format '{{index .Labels "io.rowboat.fixture"}}' localhost/rowboat-ssh-test:1)" = ssh
podman image exists docker.io/library/postgres:18
work=$(mktemp -d "$TMPDIR/rowboat-transport.XXXXXXXX")
network="blood-$(basename "$work" | tr '[:upper:]' '[:lower:]')"
postgres_id=
ssh_id=
cleanup() {
    if [[ -n $ssh_id ]]; then podman rm -f --time=0 "$ssh_id" >/dev/null; fi
    if [[ -n $postgres_id ]]; then podman rm -f --time=0 "$postgres_id" >/dev/null; fi
    if [[ -n $network_id ]]; then podman network rm "$network_id" >/dev/null; fi
    rm -rf -- "$work"
}
network_id=
trap cleanup EXIT
mkdir "$work"/{server,client,sshd,state}
generate() {
    openssl req -new -x509 -newkey rsa:2048 -nodes -days 1 -subj /CN=Disposable \
        -addext 'basicConstraints=critical,CA:TRUE' -keyout "$work/ca.key" -out "$work/server/ca.crt"
    openssl req -new -x509 -newkey rsa:2048 -nodes -days 1 -subj /CN=Untrusted \
        -keyout "$work/wrong.key" -out "$work/client/wrong-ca.crt"
    for side in server client; do
        local subject=rowboat_cert
        if [[ $side = server ]]; then subject=postgres.rowboat.test; fi
        openssl req -new -newkey rsa:2048 -nodes -subj "/CN=$subject" \
            -keyout "$work/$side/$side.key" -out "$work/$side/$side.csr"
        printf 'basicConstraints=critical,CA:FALSE\nextendedKeyUsage=%sAuth\n' "$side" > "$work/$side.ext"
        if [[ $side = server ]]; then printf 'subjectAltName=DNS:localhost,DNS:postgres.rowboat.test\n' >> "$work/$side.ext"; fi
        openssl x509 -req -days 1 -in "$work/$side/$side.csr" -CA "$work/server/ca.crt" -CAkey "$work/ca.key" \
            -CAcreateserial -extfile "$work/$side.ext" -out "$work/$side/$side.crt"
    done
    openssl pkey -in "$work/client/client.key" -aes256 -passout pass:temporary -out "$work/client/encrypted.key"
    ssh-keygen -q -t ed25519 -N '' -f "$work/sshd/host_key"
    ssh-keygen -q -t ed25519 -N '' -f "$work/client/identity"
    cp "$work/client/identity.pub" "$work/sshd/authorized_keys"
    printf '[127.0.0.1]:12222 %s\n' "$(cat "$work/sshd/host_key.pub")" > "$work/client/known_hosts"
    printf '[127.0.0.1]:12222 %s\n' "$(cat "$work/client/identity.pub")" > "$work/client/wrong_known_hosts"
}
generate >"$work/generate.log" 2>&1
cat > "$work/server/pg_hba.conf" <<'EOF'
local all all trust
hostnossl all rowboat_plain all scram-sha-256
hostssl all rowboat_plain all reject
hostnossl all all all reject
hostssl all rowboat_cert all cert
hostssl all all all scram-sha-256
EOF
cat > "$work/sshd/sshd_config" <<'EOF'
ListenAddress 0.0.0.0
HostKey /fixture/host_key
AuthorizedKeysFile /fixture/authorized_keys
PermitRootLogin prohibit-password
PasswordAuthentication no
KbdInteractiveAuthentication no
UsePAM no
AllowTcpForwarding yes
PermitTTY no
X11Forwarding no
EOF
network_id=$(podman network create --label io.rowboat.fixture=blood-transport "$network")
postgres_id=$(podman run -d --pull=never --network "$network" --network-alias postgres.rowboat.test \
    --network-alias wrong-postgres.rowboat.test --label io.rowboat.fixture=blood-transport \
    -p 127.0.0.1:15434:5432 -e POSTGRES_PASSWORD=rowboat-test -e POSTGRES_DB=rowboat \
    --tmpfs /var/lib/postgresql --tmpfs /secure -v "$work/server:/fixture:ro,z" \
    --entrypoint bash docker.io/library/postgres:18 -ec '
    cp /fixture/{ca.crt,server.crt,server.key,pg_hba.conf} /secure/
    chown -R postgres:postgres /secure
    chmod 700 /secure
    chmod 600 /secure/*
    exec docker-entrypoint.sh postgres -c ssl=on -c ssl_ca_file=/secure/ca.crt \
      -c ssl_cert_file=/secure/server.crt -c ssl_key_file=/secure/server.key -c hba_file=/secure/pg_hba.conf')
ssh_id=$(podman run -d --pull=never --network "$network" --label io.rowboat.fixture=blood-transport \
    -p 127.0.0.1:12222:22 -v "$work/sshd:/fixture:ro,z" localhost/rowboat-ssh-test:1)
unset KEEL_DATA_DIR ROWBOAT_URL KEEL_URL KEEL_PASSWORD ROWBOAT_SSH_KNOWN_HOSTS KEEL_SSH_KNOWN_HOSTS
export ROWBOAT_DATA_DIR="$work/state" ROWBOAT_PASSWORD=rowboat-test
url="postgres://postgres@localhost:15434/rowboat?sslmode=verify-full&sslrootcert=$work/server/ca.crt"
ctl=("${ROWBOAT_TEST_CTL:-$PWD/bin/rowboatctl}")
for attempt in {1..60}; do
    if "${ctl[@]}" --url "$url" ping > /dev/null 2>&1; then break; fi
    if [[ "$attempt" = 60 ]]; then echo 'TLS fixture failed to start.' >&2; exit 1; fi
    sleep 0.3
done
reject() {
    if "$@" >"$work/denied.out" 2>"$work/denied.err"; then echo 'Expected refusal' >&2; exit 1; fi
    test ! -s "$work/denied.out"
    if grep -q rowboat-test "$work/denied.err"; then echo 'Credential escaped!' >&2; exit 1; fi
}
reject "${ctl[@]}" --url "${url/localhost/127.0.0.1}" ping
reject "${ctl[@]}" --url "${url/server\/ca/client\/wrong-ca}" ping
reject "${ctl[@]}" --url "${url/postgres@/rowboat_cert@}" ping
"${ctl[@]}" --url "$url" query --sql "CREATE ROLE rowboat_cert LOGIN; GRANT CREATE ON SCHEMA public TO rowboat_cert"
printf "CREATE ROLE rowboat_plain LOGIN PASSWORD '%s';\n" "$ROWBOAT_PASSWORD" > "$work/plain.sql"
"${ctl[@]}" --url "$url" query --file "$work/plain.sql"
mtls="${url/postgres@/rowboat_cert@}&sslcert=$work/client/client.crt&sslkey=$work/client/client.key"
ROWBOAT_PASSWORD='' "${ctl[@]}" --url "$mtls" ping
reject "${ctl[@]}" --url "${mtls/client\/client.key/wrong.key}" ping
# A service can otherwise redirect the connection, select a client identity,
# or supply other options before libpq processes environment defaults.
home=$work/isolated
mkdir -m 700 "$home" "$home/.postgresql"
cp "$work/client/client.crt" "$home/.postgresql/postgresql.crt"
cp "$work/client/client.key" "$home/.postgresql/postgresql.key"
cp "$work/client/wrong-ca.crt" "$home/.postgresql/root.crt"
printf 'localhost:15434:rowboat:postgres:rowboat-test\n' > "$home/.pgpass"
printf '[ambient]\ntarget_session_attrs=standby\n' > "$home/.pg_service.conf"
env HOME="$home" PGSERVICE=ambient PGREQUIREAUTH=bad PGSSLCERTMODE=bad PGSSLMODE=bad PGSSLMAXPROTOCOLVERSION=bad \
    PGTZ=bad PGDATESTYLE=bad PGOPTIONS=-cBadSetting=off PGHOSTADDR=192.0.2.1 \
    "${ctl[@]}" --url "$url" query --sql "SELECT current_setting('TimeZone') AS z,current_setting('DateStyle') AS d" \
    --format json | jq -e '.[0] == {"z":"UTC","d":"ISO, MDY"}'
env HOME="$home" "${ctl[@]}" --url "postgres://postgres@localhost:15434/rowboat?sslmode=require" ping
reject env HOME="$home" PGPASSWORD=rowboat-test PGPASSFILE="$home/.pgpass" ROWBOAT_PASSWORD='' "${ctl[@]}" --url "$url" ping
reject env HOME="$home" PGSSLCERT="$work/client/client.crt" PGSSLKEY="$work/client/client.key" \
    "${ctl[@]}" --url "${url/postgres@/rowboat_cert@}" ping
reject env HOME="$home" "${ctl[@]}" --url "${mtls%&sslkey=*}" ping
reject env HOME="$home" PGSSLROOTCERT="$work/server/ca.crt" "${ctl[@]}" --url "${url%&sslrootcert=*}" ping
reject "${ctl[@]}" --url "${mtls/client\/client.key/client\/encrypted.key}" ping < /dev/null
if grep -qi 'enter pem' "$work/denied.err"; then echo 'Unexpected key prompt' >&2; exit 1; fi
echo 'PostgreSQL profile credentials, service, startup options and TLS identity isolated.'
jq -n --arg work "$work" '{connections:[{id:"test-pg",name:"SSH",engine:"Postgres",host:"postgres.rowboat.test",
    group:"Local",color:"blue",read_only:false,
    port:5432,database:"rowboat",username:"rowboat_cert",ssl_mode:"verify-full",ssl_ca:($work+"/server/ca.crt"),
    ssl_cert:($work+"/client/client.crt"),ssl_key:($work+"/client/client.key"),
    ssh:{host:"127.0.0.1",port:12222,username:"root",identity_file:($work+"/client/identity")}}]}' > "$work/state/state.json"
export ROWBOAT_PASSWORD=''
ssh=("${ctl[@]}" --connection test-pg --ssh-known-hosts "$work/client/known_hosts")
"${ssh[@]}" ping
reject "${ctl[@]}" --connection test-pg --ssh-known-hosts "$work/client/wrong_known_hosts" ping
ROWBOAT_PASSWORD=rowboat-test python3 -u scripts/check-ssh.py "$work" "$url" "${ctl[0]}"
"${ssh[@]}" query --sql "CREATE TABLE fixture(id int PRIMARY KEY, v text); INSERT INTO fixture SELECT i,repeat('τ',100) FROM generate_series(1,5000) i"
"${ssh[@]}" backup "$work/secure.sql"
test "$(stat -c %a "$work/secure.sql")" = 600
test "$(stat -c %s "$work/secure.sql")" -gt 1000000
reject "${ssh[@]}" backup "$work/secure.sql"
reject "${ssh[@]}" --read-only restore "$work/secure.sql"
"${ssh[@]}" query --sql "DROP TABLE fixture"
"${ssh[@]}" restore "$work/secure.sql"
"${ssh[@]}" query --sql "SELECT count(*) AS n FROM fixture WHERE v=repeat('τ',100)" --format json | jq -e '.[0].n=="5000"'
printf 'DELETE FROM fixture;\nSELECT nonexistent_column;\n' > "$work/bad.sql"
reject "${ssh[@]}" restore "$work/bad.sql"
"${ssh[@]}" query --sql "SELECT count(*) AS n FROM fixture" --format json | jq -e '.[0].n=="5000"'
sed -i 's/postgres.rowboat.test/wrong-postgres.rowboat.test/' "$work/state/state.json"
reject "${ssh[@]}" ping
test -z "$(podman ps -aq --filter label=io.rowboat.connection-id=test-pg)"
echo 'TLS, mTLS, SSH host verification, Podman client backup, restore and rollback passed.'
