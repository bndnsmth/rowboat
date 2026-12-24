// Linux WindowHost adapter. Blood owns the semantic tree, focus, actions and
// text. Expose its incremental updates through the system ATK/AT-SPI bridge,
// which owns D-Bus registration, caching, event formats and client dispatch.
#define _POSIX_C_SOURCE 200809L
#include "linux/ui_linux.h"
#include <atk/atk.h>
#include <atk-bridge.h>
#include <errno.h>
#include <math.h>
#include <string.h>

#define UI_ALERT 64u
#define UI_EXPANDABLE 128u

typedef struct {
    AtkObject base;
    UiA11yNode node;
    UiLinuxA11y *window;               // cleared before the host is retired
    GPtrArray *children;               // borrowed; the window owns each node
    char *text;
    bool retired;
} BloodAccessible;
typedef AtkObjectClass BloodAccessibleClass;
typedef BloodAccessible BloodButton;
typedef BloodAccessibleClass BloodButtonClass;
typedef BloodAccessible BloodField;
typedef BloodAccessibleClass BloodFieldClass;

struct UiLinuxA11y {
    BloodAccessible *frame;
    GHashTable *nodes;
    uint64_t host;
    uint64_t focus;
    bool active;
};
static BloodAccessible *application;
static bool bridge_ready;

static void component_iface(AtkComponentIface *);
static void action_iface(AtkActionIface *);
static void text_iface(AtkTextIface *);
G_DEFINE_TYPE_WITH_CODE(BloodAccessible, blood_accessible, ATK_TYPE_OBJECT,
                        G_IMPLEMENT_INTERFACE(ATK_TYPE_COMPONENT, component_iface))
G_DEFINE_TYPE_WITH_CODE(BloodButton, blood_button, blood_accessible_get_type(),
                        G_IMPLEMENT_INTERFACE(ATK_TYPE_ACTION, action_iface))
G_DEFINE_TYPE_WITH_CODE(BloodField, blood_field, blood_accessible_get_type(),
                        G_IMPLEMENT_INTERFACE(ATK_TYPE_TEXT, text_iface))

static void blood_button_init(BloodButton *b) { (void)b; }
static void blood_field_init(BloodField *b) { (void)b; }
static void blood_button_class_init(BloodButtonClass *c) { (void)c; }
static void blood_field_class_init(BloodFieldClass *c) { (void)c; }
static void blood_accessible_init(BloodAccessible *b) {
    b->children = g_ptr_array_new();
    b->text = g_strdup("");
}
static void dispose_node(GObject *o) {
    BloodAccessible *b = (BloodAccessible *)o;
    g_ptr_array_free(b->children, TRUE);
    g_free(b->text);
    G_OBJECT_CLASS(blood_accessible_parent_class)->finalize(o);
}
static gint child_count(AtkObject *o) { return ((BloodAccessible *)o)->children->len; }
static AtkObject *child_at(AtkObject *o, gint i) {
    GPtrArray *a = ((BloodAccessible *)o)->children;
    return i < 0 || (guint)i >= a->len ? NULL : g_object_ref(a->pdata[i]);
}
static gint position(AtkObject *o) {
    BloodAccessible *p = (BloodAccessible *)atk_object_get_parent(o);
    guint i;
    return p && g_ptr_array_find(p->children, o, &i) ? (gint)i : -1;
}
static bool button(uint8_t role) {
    return role == UI_A11Y_ROLE_BUTTON || role == UI_A11Y_ROLE_SWITCH;
}
static bool focusable(const UiA11yNode *node) {
    return button(node->role) || node->role == UI_A11Y_ROLE_TEXT_FIELD ||
           (node->role == UI_A11Y_ROLE_GRID && (node->flags & UI_A11Y_FLAG_SELECTABLE));
}
static AtkStateSet *states(AtkObject *o) {
    BloodAccessible *b = (BloodAccessible *)o;
    AtkStateSet *set = atk_state_set_new();
    if (b->retired) {
        atk_state_set_add_state(set, ATK_STATE_DEFUNCT);
        return set;
    }
    unsigned f = b->node.flags;
    atk_state_set_add_state(set, ATK_STATE_VISIBLE);
    atk_state_set_add_state(set, ATK_STATE_SHOWING);
    if (!(f & UI_A11Y_FLAG_DISABLED)) {
        atk_state_set_add_state(set, ATK_STATE_ENABLED);
        atk_state_set_add_state(set, ATK_STATE_SENSITIVE);
        if (focusable(&b->node))
            atk_state_set_add_state(set, ATK_STATE_FOCUSABLE);
    }
    if (b->window && b->window->active) {
        if (b == b->window->frame) atk_state_set_add_state(set, ATK_STATE_ACTIVE);
        if (b->node.id && b->node.id == b->window->focus)
            atk_state_set_add_state(set, ATK_STATE_FOCUSED);
    }
    if (b->node.role == UI_A11Y_ROLE_SWITCH) atk_state_set_add_state(set, ATK_STATE_CHECKABLE);
    if (b->node.role == UI_A11Y_ROLE_TEXT_FIELD && !(f & (UI_A11Y_FLAG_READ_ONLY | UI_A11Y_FLAG_DISABLED)))
        atk_state_set_add_state(set, ATK_STATE_EDITABLE);
    if (f & UI_A11Y_FLAG_READ_ONLY) atk_state_set_add_state(set, ATK_STATE_READ_ONLY);
    if (f & UI_A11Y_FLAG_CHECKED) atk_state_set_add_state(set, ATK_STATE_CHECKED);
    if (f & UI_A11Y_FLAG_SELECTABLE) atk_state_set_add_state(set, ATK_STATE_SELECTABLE);
    if (f & UI_A11Y_FLAG_SELECTED) atk_state_set_add_state(set, ATK_STATE_SELECTED);
    if (f & (UI_A11Y_FLAG_EXPANDED | UI_EXPANDABLE)) atk_state_set_add_state(set, ATK_STATE_EXPANDABLE);
    if (f & UI_A11Y_FLAG_EXPANDED) atk_state_set_add_state(set, ATK_STATE_EXPANDED);
    if (b->node.role == UI_A11Y_ROLE_DIALOG) atk_state_set_add_state(set, ATK_STATE_MODAL);
    return set;
}
static void blood_accessible_class_init(BloodAccessibleClass *c) {
    G_OBJECT_CLASS(c)->finalize = dispose_node;
    c->get_n_children = child_count;
    c->ref_child = child_at;
    c->get_index_in_parent = position;
    c->ref_state_set = states;
}

// Post through the same generation-checked, bounded host inbox as keyboard
// input. An AT-SPI client holding a retired object cannot invoke its new owner.
static gboolean post(BloodAccessible *b, uint32_t op) {
    uint64_t id = b->node.id;
    if (!b->window || !id || b->retired || (b->node.flags & UI_A11Y_FLAG_DISABLED)) return FALSE;
    if (op == UI_A11Y_ACT_FOCUS ? !focusable(&b->node) : !button(b->node.role)) return FALSE;
    return blood_linux_post_event(b->window->host, UI_EV_A11Y_ACTION, op, (int32_t)id, (int32_t)(id >> 32)) != 0;
}
static gboolean grab(AtkComponent *o) { return post((BloodAccessible *)o, UI_A11Y_ACT_FOCUS); }
static gboolean press(AtkAction *o, gint index) {
    return index == 0 && post((BloodAccessible *)o, UI_A11Y_ACT_PRESS);
}
static const gchar *action_name(AtkAction *o, gint index) {
    (void)o;
    return index == 0 ? "click" : NULL;
}
static gint action_count(AtkAction *o) { return !((BloodAccessible *)o)->retired; }
static void action_iface(AtkActionIface *i) {
    i->get_n_actions = action_count;
    i->get_name = action_name;
    i->get_localized_name = action_name;
    i->do_action = press;
}
static void extents(AtkComponent *o, gint *x, gint *y, gint *w, gint *h, AtkCoordType coords) {
    BloodAccessible *b = (BloodAccessible *)o;
    float left = b->node.x, top = b->node.y;
    // On Wayland the compositor does not expose a global window origin.
    if (coords != ATK_XY_PARENT) {
        for (AtkObject *a = atk_object_get_parent(ATK_OBJECT(o)); a; a = atk_object_get_parent(a)) {
            left += ((BloodAccessible *)a)->node.x;
            top += ((BloodAccessible *)a)->node.y;
        }
    }
    if (x) *x = (gint)lroundf(left);
    if (y) *y = (gint)lroundf(top);
    if (w) *w = (gint)lroundf(b->node.w);
    if (h) *h = (gint)lroundf(b->node.h);
}
static void component_iface(AtkComponentIface *i) {
    i->get_extents = extents;
    i->grab_focus = grab;
}
static gint length(AtkText *o) { return (gint)g_utf8_strlen(((BloodAccessible *)o)->text, -1); }
static gchar *substring(AtkText *o, gint start, gint end) {
    gint n = length(o);
    start = CLAMP(start, 0, n);
    end = end < 0 ? n : CLAMP(end, start, n);
    return g_utf8_substring(((BloodAccessible *)o)->text, start, end);
}
static gunichar character(AtkText *o, gint at) {
    if (at < 0 || at >= length(o)) return 0;
    return g_utf8_get_char(g_utf8_offset_to_pointer(((BloodAccessible *)o)->text, at));
}
static void text_iface(AtkTextIface *i) {
    i->get_text = substring;
    i->get_character_count = length;
    i->get_character_at_offset = character;
}

static AtkRole role_of_node(const UiA11yNode *n) {
    if (n->flags & UI_ALERT) return ATK_ROLE_ALERT;
    switch (n->role) {
    case UI_A11Y_ROLE_GRID: return ATK_ROLE_TABLE;
    case UI_A11Y_ROLE_SCROLL_VIEW: return ATK_ROLE_SCROLL_PANE;
    case UI_A11Y_ROLE_LIST: return ATK_ROLE_LIST;
    case UI_A11Y_ROLE_LIST_ITEM: return ATK_ROLE_LIST_ITEM;
    case UI_A11Y_ROLE_HEADING: return ATK_ROLE_HEADING;
    case UI_A11Y_ROLE_LABEL: return ATK_ROLE_LABEL;
    case UI_A11Y_ROLE_BUTTON: return ATK_ROLE_PUSH_BUTTON;
    case UI_A11Y_ROLE_TEXT_FIELD: return ATK_ROLE_ENTRY;
    case UI_A11Y_ROLE_SWITCH: return ATK_ROLE_CHECK_BOX;
    case UI_A11Y_ROLE_DIALOG: return ATK_ROLE_DIALOG;
    case UI_A11Y_ROLE_EMBED: return ATK_ROLE_EMBEDDED;
    default: return ATK_ROLE_PANEL;
    }
}
static GType type_for(uint8_t role) {
    if (button(role)) return blood_button_get_type();
    if (role == UI_A11Y_ROLE_TEXT_FIELD) return blood_field_get_type();
    return blood_accessible_get_type();
}
static BloodAccessible *new_node(UiLinuxA11y *a, uint8_t role) {
    BloodAccessible *b = g_object_new(type_for(role), NULL);
    atk_object_initialize(ATK_OBJECT(b), NULL);
    b->window = a;
    return b;
}
static BloodAccessible *lookup(UiLinuxA11y *a, uint64_t id) {
    return id ? g_hash_table_lookup(a->nodes, &id) : NULL;
}
static void detach(BloodAccessible *b) {
    AtkObject *o = ATK_OBJECT(b);
    BloodAccessible *p = (BloodAccessible *)atk_object_get_parent(o);
    gint ix = position(o);
    if (ix < 0) return;
    g_ptr_array_remove_index(p->children, (guint)ix);
    g_signal_emit_by_name(p, "children-changed::remove", ix, b, NULL);
    atk_object_set_parent(o, NULL);
}
static void attach(BloodAccessible *p, BloodAccessible *b) {
    if (atk_object_get_parent(ATK_OBJECT(b)) == ATK_OBJECT(p)) return;
    detach(b);
    // An overlay can reparent a surviving id. Never publish a cycle.
    for (AtkObject *a = ATK_OBJECT(p); a; a = atk_object_get_parent(a))
        if (a == ATK_OBJECT(b)) return;
    guint i = p->children->len;
    while (i > 0) {
        BloodAccessible *prev = p->children->pdata[i - 1];
        if (prev->node.y < b->node.y || (prev->node.y == b->node.y && prev->node.x <= b->node.x)) break;
        --i;
    }
    g_ptr_array_insert(p->children, i, b);
    atk_object_set_parent(ATK_OBJECT(b), ATK_OBJECT(p));
    g_signal_emit_by_name(p, "children-changed::add", i, b, NULL);
}
static void retire(BloodAccessible *b) {
    while (b->children->len) detach(b->children->pdata[b->children->len - 1]);
    detach(b);
    b->window = NULL;
    b->retired = true;
    atk_object_notify_state_change(ATK_OBJECT(b), ATK_STATE_DEFUNCT, TRUE);
    g_clear_pointer(&b->text, g_free);
    b->text = g_strdup("");
}
static void drop(UiLinuxA11y *a, uint64_t id) {
    BloodAccessible *b = lookup(a, id);
    if (!b) return;
    retire(b);
    g_hash_table_remove(a->nodes, &id);
}
static void notify_focus(UiLinuxA11y *a, bool on) {
    BloodAccessible *b = lookup(a, a->focus);
    if (b) atk_object_notify_state_change(ATK_OBJECT(b), ATK_STATE_FOCUSED, on);
}
void ui_linux_a11y_focus(UiLinuxA11y *a, bool active) {
    if (!a || a->active == active) return;
    a->active = active;
    atk_object_notify_state_change(ATK_OBJECT(a->frame), ATK_STATE_ACTIVE, active);
    notify_focus(a, active);
}
void ui_linux_a11y_title(UiLinuxA11y *a, const char *title) {
    if (a) atk_object_set_name(ATK_OBJECT(a->frame), title);
}
static AtkObject *root(void) { return ATK_OBJECT(application); }
static const char *toolkit(void) { return "Blood UI"; }
static const char *version(void) { return "0.0.19"; }

bool ui_linux_a11y_available(void) {
    const char *off = g_getenv("NO_AT_BRIDGE");
    return (!off || !*off || !strcmp(off, "0")) &&
           (g_getenv("DBUS_SESSION_BUS_ADDRESS") || g_getenv("AT_SPI_BUS_ADDRESS"));
}
UiLinuxA11y *ui_linux_a11y_create(const char *title, uint64_t host, bool active) {
    if (!application) {
        application = new_node(NULL, UI_A11Y_ROLE_GROUP);
        atk_object_set_role(root(), ATK_ROLE_APPLICATION);
        atk_object_set_name(root(), "Rowboat");
        AtkUtilClass *util = g_type_class_ref(ATK_TYPE_UTIL);
        util->get_root = root;
        util->get_toolkit_name = toolkit;
        util->get_toolkit_version = version;
        if (!g_get_prgname()) g_set_prgname("rowboat");
        bridge_ready = atk_bridge_adaptor_init(NULL, NULL) == 0;
    }
    UiLinuxA11y *a = g_new0(UiLinuxA11y, 1);
    a->host = host;
    a->nodes = g_hash_table_new_full(g_int64_hash, g_int64_equal, NULL, g_object_unref);
    a->frame = new_node(a, UI_A11Y_ROLE_GROUP);
    atk_object_set_role(ATK_OBJECT(a->frame), ATK_ROLE_FRAME);
    ui_linux_a11y_title(a, title);
    attach(application, a->frame);
    ui_linux_a11y_focus(a, active);
    return a;
}
void ui_linux_a11y_destroy(UiLinuxA11y *a) {
    if (!a) return;
    GHashTableIter iter;
    gpointer key, value;
    g_hash_table_iter_init(&iter, a->nodes);
    while (g_hash_table_iter_next(&iter, &key, &value)) retire(value);
    g_hash_table_destroy(a->nodes);
    retire(a->frame);
    g_object_unref(a->frame);
    g_free(a);
}

static char *slice(const uint8_t *bytes, uint64_t total, uint32_t at, uint32_t n) {
    if (!bytes || !n || (uint64_t)at + n > total) return g_strdup("");
    return g_utf8_make_valid((const char *)bytes + at, n);
}
static void update_node(UiLinuxA11y *a, const UiA11yNode *node, const uint8_t *bytes, uint64_t len) {
    BloodAccessible *b = lookup(a, node->id);
    if (b && type_for(b->node.role) != type_for(node->role)) {
        drop(a, node->id);
        b = NULL;
    }
    if (!b) {
        b = new_node(a, node->role);
        b->node.id = node->id;
        g_hash_table_insert(a->nodes, &b->node.id, b);
    }
    AtkObject *o = ATK_OBJECT(b);
    unsigned before = b->node.flags;
    b->node = *node;
    AtkRole role = role_of_node(node);
    if (atk_object_get_role(o) != role) atk_object_set_role(o, role);
    char *label = slice(bytes, len, node->label_at, node->label_len);
    char *value = slice(bytes, len, node->value_at, node->value_len);
    const char *name = node->role != UI_A11Y_ROLE_TEXT_FIELD && *value ? value : label;
    if (g_strcmp0(atk_object_get_name(o), name)) atk_object_set_name(o, name);
    if (node->role == UI_A11Y_ROLE_TEXT_FIELD && strcmp(b->text, value)) {
        if (*b->text) g_signal_emit_by_name(b, "text-changed::delete", 0, length(ATK_TEXT(b)));
        g_free(b->text);
        b->text = g_steal_pointer(&value);
        if (*b->text) g_signal_emit_by_name(b, "text-changed::insert", 0, length(ATK_TEXT(b)));
    }
    g_free(label);
    g_free(value);
    unsigned diff = before ^ node->flags;
    if (diff & UI_A11Y_FLAG_CHECKED)
        atk_object_notify_state_change(o, ATK_STATE_CHECKED, !!(node->flags & UI_A11Y_FLAG_CHECKED));
    if (diff & UI_A11Y_FLAG_SELECTED)
        atk_object_notify_state_change(o, ATK_STATE_SELECTED, !!(node->flags & UI_A11Y_FLAG_SELECTED));
    if (diff & UI_A11Y_FLAG_EXPANDED)
        atk_object_notify_state_change(o, ATK_STATE_EXPANDED, !!(node->flags & UI_A11Y_FLAG_EXPANDED));
    if (diff & UI_A11Y_FLAG_DISABLED) {
        atk_object_notify_state_change(o, ATK_STATE_ENABLED, !(node->flags & UI_A11Y_FLAG_DISABLED));
        atk_object_notify_state_change(o, ATK_STATE_SENSITIVE, !(node->flags & UI_A11Y_FLAG_DISABLED));
    }
}

bool ui_linux_a11y_update(UiLinuxA11y *a, const UiA11yNode *nodes, uint64_t count,
                          const uint64_t *removed, uint64_t removed_count,
                          const uint8_t *bytes, uint64_t len, uint64_t focus, bool changed) {
    if (!a || (count && !nodes) || (removed_count && !removed)) return false;
    if (changed && a->active) notify_focus(a, false);
    for (uint64_t i = 0; i < removed_count; ++i) drop(a, removed[i]);
    for (uint64_t i = 0; i < count; ++i)
        if (nodes[i].id) update_node(a, &nodes[i], bytes, len);
    // All parents are now available, including those replaced in this update.
    // Unchanged children of replaced parents must be linked again as well.
    GHashTableIter iter;
    gpointer key, value;
    g_hash_table_iter_init(&iter, a->nodes);
    while (g_hash_table_iter_next(&iter, &key, &value)) {
        BloodAccessible *b = value;
        BloodAccessible *p = lookup(a, b->node.parent);
        attach(p ? p : a->frame, b);
        if (!p && !b->node.parent) {
            a->frame->node.w = b->node.w;
            a->frame->node.h = b->node.h;
        }
    }
    if (changed) {
        a->focus = focus;
        if (a->active) notify_focus(a, true);
    }
    return true;
}

bool ui_linux_a11y_announce(UiLinuxA11y *a, const uint8_t *bytes, uint64_t len, bool polite) {
    (void)polite;
    if (!a || !bytes || !len || len > G_MAXINT || !g_signal_lookup("announcement", ATK_TYPE_OBJECT))
        return false;
    char *text = slice(bytes, len, 0, (uint32_t)len);
    g_signal_emit_by_name(a->frame, "announcement", text);
    g_free(text);
    return true;
}

// Merge the bridge's descriptors and timer into the existing Wayland/XCB
// wait. All ATK calls run on the UI thread; an idle window needs no timer
// polling, background copier, or extra thread to answer a screen reader.
int ui_linux_a11y_poll(struct pollfd *shell, nfds_t count, int timeout) {
    if (!bridge_ready || count > 2) return poll(shell, count, timeout);
    GMainContext *ctx = g_main_context_default();
    if (!g_main_context_acquire(ctx)) return poll(shell, count, timeout);
    gint priority, deadline;
    GPollFD local[34], *fds = local;
    gint cap = 32;
    if (g_main_context_prepare(ctx, &priority)) timeout = 0;
    gint n = g_main_context_query(ctx, priority, &deadline, fds, cap);
    while (n > cap) {
        if (fds != local) g_free(fds);
        cap = n;
        fds = g_new(GPollFD, (size_t)cap + 2);
        n = g_main_context_query(ctx, priority, &deadline, fds, cap);
    }
    if (deadline >= 0 && (timeout < 0 || deadline < timeout)) timeout = deadline;
    for (nfds_t j = 0; j < count; ++j)
        fds[n+j] = (GPollFD){ .fd = shell[j].fd, .events = (gushort)shell[j].events };
    int result = g_poll(fds, (guint)n + (guint)count, timeout);
    int saved_errno = errno;
    if (result >= 0) {
        result = 0;
        for (nfds_t j = 0; j < count; ++j) {
            shell[j].revents = (short)fds[n+j].revents;
            if (shell[j].revents) ++result;
        }
        if (g_main_context_check(ctx, priority, fds, n)) g_main_context_dispatch(ctx);
    }
    if (fds != local) g_free(fds);
    g_main_context_release(ctx);
    errno = saved_errno;
    return result;
}
