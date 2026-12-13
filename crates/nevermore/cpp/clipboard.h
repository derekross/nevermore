#pragma once
// Pictures on the clipboard, for pasting into a post.

#include <QtCore/QString>

namespace nevermore {
// What a paste would attach: local picture or video files copied in a file
// manager, or else a copied image saved as a PNG in `dir`. A JSON array of
// file paths; "[]" when the clipboard holds neither.
QString clipboard_media(const QString& dir);
}
