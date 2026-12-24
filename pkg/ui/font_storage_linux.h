#pragma once

// A sized face owns one reference to its file until after FT_Done_Face.
// The renderer and measurement worker share only immutable bytes.
typedef struct UiFontFile UiFontFile;
FT_Error ui_open_font(FT_Library library, const char *path, FT_Long index,
                      FT_Face *face, UiFontFile **file);
void ui_release_font_file(UiFontFile *file);
bool ui_font_file_current(const UiFontFile *file, const char *path);
