import {React} from '../runtime.js';
const { useEffect, useRef, useState } = React;
import { studio, isNative, describeError } from '../bridge.js';
import { duration } from '../view-model.js';
import { Icon } from './Icon.js';
export function AudioPlayer({ take }) {
    const audio = useRef(null);
    const [playing, setPlaying] = useState(false);
    const [time, setTime] = useState(0);
    const [peaks, setPeaks] = useState([]);
    const [waveformFailure, setWaveformFailure] = useState('');
    const [playbackFailure, setPlaybackFailure] = useState('');
    useEffect(() => { let live = true; setTime(0); setPlaying(false); setWaveformFailure(''); setPlaybackFailure(''); studio.waveform(take.id).then(p => { if (live)
        setPeaks(p); }).catch(e => { if (live)
        setWaveformFailure(describeError(e).message); }); return () => { live = false; audio.current?.pause(); }; }, [take.id]);
    useEffect(() => { const stopOther = (e) => { if (e.detail !== take.id)
        audio.current?.pause(); }; window.addEventListener('speech-audition', stopOther); return () => window.removeEventListener('speech-audition', stopOther); }, [take.id]);
    async function toggle() { const el = audio.current; if (!el)
        return; if (playing)
        el.pause();
    else {
        try {
            window.dispatchEvent(new CustomEvent('speech-audition', { detail: take.id }));
            await el.play();
        }
        catch {
            setPlaying(false);
            setPlaybackFailure('Audio playback could not start. Check the output device and try again.');
        }
    } }
    return React.createElement("div", { className: "player" },
        React.createElement("div", { className: "waveform", role: "img", "aria-label": isNative ? 'Measured audio waveform' : 'Synthetic preview waveform' }, peaks.map((p, i) => React.createElement("i", { key: i, style: { height: `${Math.max(3, Math.min(1, p) * 96)}%` }, className: i / peaks.length <= time / take.audio.duration_seconds ? 'played' : '' }))),
        React.createElement("div", { className: "transport" },
            React.createElement("button", { className: "play-button", "aria-label": playing ? 'Pause audio' : 'Play audio', onClick: () => void toggle() },
                React.createElement(Icon, { name: playing ? 'pause' : 'play', size: 17 })),
            React.createElement("input", { "aria-label": "Seek audio", type: "range", min: 0, max: take.audio.duration_seconds, step: 0.01, value: time, onChange: e => { if (audio.current)
                    audio.current.currentTime = Number(e.target.value); setTime(Number(e.target.value)); } }),
            React.createElement("span", { className: "mono" },
                duration(time),
                " ",
                React.createElement("em", null,
                    "/ ",
                    duration(take.audio.duration_seconds))),
            React.createElement("label", { className: "monitor" },
                "Monitor",
                React.createElement("input", { "aria-label": "Monitor volume", type: "range", min: 0, max: 1, step: 0.01, defaultValue: 0.65, onChange: e => { if (audio.current)
                        audio.current.volume = Number(e.target.value); } }))),
        React.createElement("audio", { ref: audio, src: studio.audioUrl(take.id), preload: "none", onLoadedMetadata: () => { if (audio.current)
                audio.current.volume = 0.65; }, onTimeUpdate: () => setTime(audio.current?.currentTime || 0), onPlay: () => setPlaying(true), onPlaying: () => { setPlaying(true); setPlaybackFailure(''); }, onPause: () => setPlaying(false), onEnded: () => setPlaying(false), onError: () => { setPlaying(false); setPlaybackFailure('Audio could not be opened. Verify the original take.'); } }),
        !isNative && React.createElement("p", { className: "hint" }, "Preview plays a quiet test tone, not generated speech."),
        waveformFailure && React.createElement("p", { className: "error-text" }, waveformFailure),
        playbackFailure && React.createElement("p", { className: "error-text", role: "alert" }, playbackFailure));
}
