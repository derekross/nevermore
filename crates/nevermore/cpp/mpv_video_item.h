#pragma once
// The libmpv video item (see mpv_video.h). Only compiled with libmpv.

#include <QtCore/QMetaObject>
#include <QtCore/QString>
#include <QtGui/QOpenGLContext>
#include <QtNetwork/QNetworkProxy>
#include <QtOpenGL/QOpenGLFramebufferObject>
#include <QtQml/qqml.h>
#include <QtQuick/QQuickFramebufferObject>
#include <QtQuick/QQuickWindow>
#include <clocale>
#include <memory>
#include <mpv/client.h>
#include <mpv/render_gl.h>

namespace nevermore_mpv {

using Handle = std::shared_ptr<mpv_handle>;

inline void* get_proc_address(void*, const char* name)
{
    QOpenGLContext* ctx = QOpenGLContext::currentContext();
    return ctx ? reinterpret_cast<void*>(ctx->getProcAddress(QByteArray(name))) : nullptr;
}

class MpvVideo;

class MpvRenderer : public QQuickFramebufferObject::Renderer {
public:
    MpvRenderer(Handle mpv, MpvVideo* item) : m_mpv(std::move(mpv)), m_item(item) {}
    ~MpvRenderer() override
    {
        if (m_ctx)
            mpv_render_context_free(m_ctx);
    }
    QOpenGLFramebufferObject* createFramebufferObject(const QSize& size) override;
    void render() override;

private:
    Handle m_mpv;
    MpvVideo* m_item;
    mpv_render_context* m_ctx = nullptr;
};

class MpvVideo : public QQuickFramebufferObject {
    Q_OBJECT
    Q_PROPERTY(QString source READ source WRITE setSource NOTIFY sourceChanged)
    Q_PROPERTY(bool muted READ muted WRITE setMuted NOTIFY mutedChanged)
    Q_PROPERTY(bool paused READ paused WRITE setPaused NOTIFY pausedChanged)
    Q_PROPERTY(bool buffering READ buffering NOTIFY bufferingChanged)
    Q_PROPERTY(bool playing READ playing NOTIFY playingChanged)
    Q_PROPERTY(QString error READ error NOTIFY errorChanged)

public:
    explicit MpvVideo(QQuickItem* parent = nullptr) : QQuickFramebufferObject(parent)
    {
        // mpv needs the C locale for numbers.
        std::setlocale(LC_NUMERIC, "C");
        mpv_handle* h = mpv_create();
        m_mpv = Handle(h, [](mpv_handle* p) { if (p) mpv_terminate_destroy(p); });
        if (!h)
            return;
        mpv_set_option_string(h, "vo", "libmpv");
        mpv_set_option_string(h, "hwdec", "auto-safe");
        mpv_set_option_string(h, "terminal", "no");
        mpv_set_option_string(h, "input-default-bindings", "no");
        mpv_set_option_string(h, "osc", "no");
        mpv_set_option_string(h, "ytdl", "no");
        mpv_set_option_string(h, "load-scripts", "no");
        mpv_set_option_string(h, "config", "no");
        mpv_set_option_string(h, "cache", "yes");
        mpv_set_option_string(h, "demuxer-max-bytes", "64MiB");
        mpv_set_option_string(h, "network-timeout", "15");
        mpv_set_option_string(h, "stream-lavf-o", "reconnect=1,reconnect_streamed=1,reconnect_delay_max=5");
        mpv_set_option_string(h, "keep-open", "yes");
        if (mpv_initialize(h) < 0) {
            m_mpv.reset();
            return;
        }
        mpv_observe_property(h, 0, "pause", MPV_FORMAT_FLAG);
        mpv_observe_property(h, 0, "paused-for-cache", MPV_FORMAT_FLAG);
        mpv_observe_property(h, 0, "core-idle", MPV_FORMAT_FLAG);
        mpv_set_wakeup_callback(h, [](void* self) {
            QMetaObject::invokeMethod(static_cast<MpvVideo*>(self), "drain", Qt::QueuedConnection);
        }, this);
        // Rendered the right way up already (FLIP_Y 0 into an FBO Qt mirrors).
    }
    ~MpvVideo() override
    {
        if (m_mpv)
            mpv_set_wakeup_callback(m_mpv.get(), nullptr, nullptr);
    }

    Renderer* createRenderer() const override
    {
        window()->setPersistentGraphics(true);
        return new MpvRenderer(m_mpv, const_cast<MpvVideo*>(this));
    }

    QString source() const { return m_source; }
    void setSource(const QString& s)
    {
        if (s == m_source)
            return;
        m_source = s;
        emit sourceChanged();
        if (!m_mpv)
            return;
        if (s.isEmpty()) {
            const char* cmd[] = { "stop", nullptr };
            mpv_command_async(m_mpv.get(), 0, cmd);
            return;
        }
        // Only web addresses: nothing local, no mpv protocols.
        if (!s.startsWith("https://") && !s.startsWith("http://")) {
            setError("Only web addresses can be played.");
            return;
        }
        const QByteArray url = s.toUtf8();
        const char* cmd[] = { "loadfile", url.constData(), nullptr };
        mpv_command_async(m_mpv.get(), 0, cmd);
    }
    bool muted() const { return m_muted; }
    void setMuted(bool m)
    {
        if (m == m_muted)
            return;
        m_muted = m;
        if (m_mpv) {
            int flag = m ? 1 : 0;
            mpv_set_property_async(m_mpv.get(), 0, "mute", MPV_FORMAT_FLAG, &flag);
        }
        emit mutedChanged();
    }
    bool paused() const { return m_paused; }
    void setPaused(bool p)
    {
        if (!m_mpv)
            return;
        int flag = p ? 1 : 0;
        mpv_set_property_async(m_mpv.get(), 0, "pause", MPV_FORMAT_FLAG, &flag);
    }
    bool buffering() const { return m_buffering; }
    bool playing() const { return m_playing; }
    QString error() const { return m_error; }

    mpv_handle* handle() const { return m_mpv.get(); }

signals:
    void sourceChanged();
    void mutedChanged();
    void pausedChanged();
    void bufferingChanged();
    void playingChanged();
    void errorChanged();

public slots:
    void drain()
    {
        while (m_mpv) {
            mpv_event* e = mpv_wait_event(m_mpv.get(), 0);
            if (!e || e->event_id == MPV_EVENT_NONE)
                break;
            if (e->event_id == MPV_EVENT_PROPERTY_CHANGE) {
                auto* p = static_cast<mpv_event_property*>(e->data);
                if (p->format != MPV_FORMAT_FLAG)
                    continue;
                const bool v = *static_cast<int*>(p->data) != 0;
                const QString name = QString::fromUtf8(p->name);
                if (name == "pause" && v != m_paused) {
                    m_paused = v;
                    emit pausedChanged();
                } else if (name == "paused-for-cache" && v != m_buffering) {
                    m_buffering = v;
                    emit bufferingChanged();
                } else if (name == "core-idle" && v == m_playing) {
                    m_playing = !v;
                    emit playingChanged();
                }
            } else if (e->event_id == MPV_EVENT_END_FILE) {
                auto* end = static_cast<mpv_event_end_file*>(e->data);
                if (end->reason == MPV_END_FILE_REASON_ERROR)
                    setError(QString::fromUtf8(mpv_error_string(end->error)));
            } else if (e->event_id == MPV_EVENT_FILE_LOADED) {
                setError(QString());
            }
        }
    }

private:
    void setError(const QString& e)
    {
        if (e == m_error)
            return;
        m_error = e;
        emit errorChanged();
    }

    Handle m_mpv;
    QString m_source;
    QString m_error;
    bool m_muted = false;
    bool m_paused = false;
    bool m_buffering = false;
    bool m_playing = false;
};

inline QOpenGLFramebufferObject* MpvRenderer::createFramebufferObject(const QSize& size)
{
    if (!m_ctx && m_mpv) {
        mpv_opengl_init_params gl { get_proc_address, nullptr };
        int advanced = 1;
        mpv_render_param params[] = {
            { MPV_RENDER_PARAM_API_TYPE, const_cast<char*>(MPV_RENDER_API_TYPE_OPENGL) },
            { MPV_RENDER_PARAM_OPENGL_INIT_PARAMS, &gl },
            { MPV_RENDER_PARAM_ADVANCED_CONTROL, &advanced },
            { MPV_RENDER_PARAM_INVALID, nullptr },
        };
        if (mpv_render_context_create(&m_ctx, m_mpv.get(), params) >= 0) {
            mpv_render_context_set_update_callback(m_ctx, [](void* item) {
                QMetaObject::invokeMethod(static_cast<MpvVideo*>(item), "update", Qt::QueuedConnection);
            }, m_item);
        } else {
            m_ctx = nullptr;
        }
    }
    QOpenGLFramebufferObjectFormat format;
    format.setAttachment(QOpenGLFramebufferObject::CombinedDepthStencil);
    return new QOpenGLFramebufferObject(size, format);
}

inline void MpvRenderer::render()
{
    if (!m_ctx)
        return;
    QOpenGLFramebufferObject* fbo = framebufferObject();
    mpv_opengl_fbo target { static_cast<int>(fbo->handle()), fbo->width(), fbo->height(), 0 };
    int flip = 0;
    mpv_render_param params[] = {
        { MPV_RENDER_PARAM_OPENGL_FBO, &target },
        { MPV_RENDER_PARAM_FLIP_Y, &flip },
        { MPV_RENDER_PARAM_INVALID, nullptr },
    };
    QQuickWindow* win = m_item->window();
    if (win)
        win->beginExternalCommands();
    mpv_render_context_render(m_ctx, params);
    if (win)
        win->endExternalCommands();
}

} // namespace nevermore_mpv

