#include "nevermore/cpp/mpv_video.h"

#ifndef NEVERMORE_MPV
namespace nevermore {
bool register_mpv_video() { return false; }
}
#else

#include "nevermore/cpp/mpv_video_item.h"
#include <QtNetwork/QNetworkProxy>
#include <QtQml/qqml.h>

namespace nevermore {
bool register_mpv_video()
{
    // mpv can't go through a SOCKS proxy: with one set, it stays off so
    // streams never bypass it.
    if (QNetworkProxy::applicationProxy().type() != QNetworkProxy::NoProxy)
        return false;
    // The item draws with OpenGL; other scene graph backends keep Qt's player.
    if (QQuickWindow::graphicsApi() != QSGRendererInterface::OpenGL)
        return false;
    qmlRegisterType<nevermore_mpv::MpvVideo>("app.nevermore.mpv", 1, 0, "MpvVideo");
    return true;
}
}

#endif
