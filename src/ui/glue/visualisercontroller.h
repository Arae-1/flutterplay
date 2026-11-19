// SPDX-License-Identifier: GPL-3.0-or-later
#pragma once

#include "core/player/audioanalysis.h"
#include "core/player/barlevels.h"
#include "core/player/waveformhistory.h"
#include "ui/glue/visualisergeometry.h"

#include <KSharedConfig>

#include <QColor>
#include <QElapsedTimer>
#include <QObject>
#include <QStringList>
#include <QTimer>

#include <deque>
#include <optional>

namespace Araeplay
{
class MpvPlayer;
class PlaybackController;

/// The visualiser: the settings, and the data for the drawing items (see VisualiserItem).
///
/// The visualiser is off by default. While it is off, or while nothing shows it, the audio filter chain of the player has no measurement
/// filter and no timer runs, so the visualiser costs nothing. The measurement filter is in the chain only while the visualiser is on and
/// the user interface shows it (setWatching()). While the filter is in the chain, a timer asks the player for the levels 30 times a
/// second, but only while a song plays. When the playback pauses or stops, the bars fall to zero and the timer stops.
///
/// The levels of the filter are ahead of the sound that the user hears, because the audio output buffers the sound. So each measurement
/// waits for kDisplayDelayMs before the bars show it. The measurement is the sound of this device: a song of a group plays through the same
/// player, so it needs no other code.
class VisualiserController : public QObject
{
    Q_OBJECT
    /// The visualiser is on. Off by default.
    Q_PROPERTY(bool enabled READ enabled WRITE setEnabled NOTIFY changed)
    /// A VisualiserStyle: 0 bars, 1 waveform, 2 mirrored bars.
    Q_PROPERTY(int style READ style WRITE setStyle NOTIFY changed)
    /// The translated name of the style now.
    Q_PROPERTY(QString styleName READ styleName NOTIFY changed)
    /// The translated names of all styles, in the order of the style number.
    Q_PROPERTY(QStringList styleNames READ styleNames CONSTANT)
    /// 0: the highlight colour of the theme. 1: the colours that the user chose.
    Q_PROPERTY(int colourMode READ colourMode WRITE setColourMode NOTIFY changed)
    Q_PROPERTY(QColor customColour READ customColour WRITE setCustomColour NOTIFY changed)
    /// The shapes change from the colour to a second colour, from the base to the tip. Only for the colours that the user chose.
    Q_PROPERTY(bool gradient READ gradient WRITE setGradient NOTIFY changed)
    Q_PROPERTY(QColor secondColour READ secondColour WRITE setSecondColour NOTIFY changed)
    /// The user interface shows the visualiser now: the strip is visible and the window is not minimised.
    Q_PROPERTY(bool watching READ watching WRITE setWatching NOTIFY watchingChanged)
    /// The system asks for less motion. The timer then runs at a low rate.
    Q_PROPERTY(bool reducedMotion READ reducedMotion WRITE setReducedMotion NOTIFY reducedMotionChanged)

public:
    enum ColourMode {
        ThemeColour,
        CustomColour,
    };
    Q_ENUM(ColourMode)

    /// The time between the measurement and the picture in milliseconds.
    static constexpr int kDisplayDelayMs = 200;
    /// The time between two pictures in milliseconds: 30 pictures a second, or 4 with reduced motion.
    static constexpr int kIntervalMs = 33;
    static constexpr int kReducedIntervalMs = 250;

    /// The player, the controller, and the configuration must outlive the object.
    VisualiserController(MpvPlayer *player, PlaybackController *playback, KSharedConfig::Ptr config, QObject *parent = nullptr);

    bool enabled() const
    {
        return m_enabled;
    }
    void setEnabled(bool enabled);
    int style() const
    {
        return static_cast<int>(m_style);
    }
    /// A number outside the styles is ignored.
    void setStyle(int style);
    QString styleName() const;
    static QStringList styleNames();
    int colourMode() const
    {
        return m_colourMode;
    }
    void setColourMode(int mode);
    QColor customColour() const
    {
        return m_customColour;
    }
    void setCustomColour(const QColor &colour);
    bool gradient() const
    {
        return m_gradient;
    }
    void setGradient(bool gradient);
    QColor secondColour() const
    {
        return m_secondColour;
    }
    void setSecondColour(const QColor &colour);
    bool watching() const
    {
        return m_watching;
    }
    void setWatching(bool watching);
    bool reducedMotion() const
    {
        return m_reducedMotion;
    }
    void setReducedMotion(bool reduced);

    /// True while the measurement filter is in the filter chain of the player.
    bool filterActive() const;
    /// True while the timer runs.
    bool running() const
    {
        return m_timer.isActive();
    }

    /// Go to the next style. After the last style, the first style follows.
    Q_INVOKABLE void nextStyle();
    /// The colour with the contrast of at least 3:1 to the background. The colour keeps its hue. A colour that has the contrast stays as it is.
    Q_INVOKABLE QColor readable(const QColor &colour, const QColor &background) const;
    /// Set the style and the colours to their defaults. The switch stays.
    Q_INVOKABLE void resetToDefaults();

    /// Show the levels of one measurement now. @p seconds is the time since the last picture. The timer calls this after the delay.
    void applyFrame(const AnalysisFrame &frame, double seconds);

    /// The data of the picture, for VisualiserItem.
    const BarLevels &bars() const
    {
        return m_bars;
    }
    const WaveformHistory &waveform() const
    {
        return m_waveform;
    }

Q_SIGNALS:
    /// A setting changed.
    void changed();
    /// The state of the view changed. The signal is not part of "changed": the strip sets this state, and its visibility follows "changed".
    void watchingChanged();
    void reducedMotionChanged();
    /// The data of the picture changed.
    void frameChanged();

private:
    struct Pending {
        AnalysisFrame frame;
        qint64 arrivedMs = 0;
    };

    void store() const;
    /// Move the measurement filter to the active player.
    void setPlayer(MpvPlayer *player);
    /// Bring the filter and the timer in line with the settings and the state of the playback.
    void refresh();
    void onAnalysis(const AnalysisFrame &frame);
    void tick();
    /// Let the picture fall one step.
    void fall(double seconds);

    MpvPlayer *m_player;
    PlaybackController *m_playback;
    KSharedConfig::Ptr m_config;

    bool m_enabled = false;
    VisualiserStyle m_style = VisualiserStyle::Bars;
    int m_colourMode = ThemeColour;
    QColor m_customColour;
    bool m_gradient = false;
    QColor m_secondColour;
    bool m_watching = false;
    bool m_reducedMotion = false;

    QTimer m_timer;
    QElapsedTimer m_clock;
    qint64 m_lastTickMs = 0;
    std::deque<Pending> m_pending;
    std::optional<AnalysisFrame> m_lastArrived;
    BarLevels m_bars;
    WaveformHistory m_waveform;
};
} // namespace Araeplay
