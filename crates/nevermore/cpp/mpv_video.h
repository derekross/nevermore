#pragma once
// MpvVideo: a QML video item drawn by libmpv (OpenGL render API), for live
// streams Qt Multimedia struggles with. Built only when libmpv is found
// (NEVERMORE_MPV); `register_mpv_video` is always there and says whether
// the type exists.

#include <cstdint>

namespace nevermore {
// Register `import app.nevermore.mpv` / `MpvVideo`. Returns false when this
// build has no mpv. Call before loading QML.
bool register_mpv_video();
}
