import {React} from '../runtime.js';
const { useState } = React;
import { isNative, studio } from '../bridge.js';
import { Icon } from '../components/Icon.js';
export function VoicesPanel({ state, busy, act, onState }) {
    const [voices, setVoices] = useState([]);
    const [selected, setSelected] = useState('');
    const [name, setName] = useState('');
    const [rate, setRate] = useState(0);
    const [volume, setVolume] = useState(100);
    const voice = voices.find(v => v.key === selected);
    return React.createElement("section", { className: "voices-panel" },
        React.createElement("div", { className: "section-heading" },
            React.createElement("div", null,
                React.createElement("span", { className: "small-label" }, "Explicit local voices"),
                React.createElement("h2", null, "Voice profiles")),
            React.createElement("button", { className: "button secondary", disabled: !isNative || busy, onClick: () => act(async () => setVoices(await studio.voices())) },
                React.createElement(Icon, { name: "refresh" }),
                "Inspect installed SAPI voices")),
        React.createElement("p", { className: "muted lead" }, "No model download. No hidden provider. A missing voice fails rather than being replaced."),
        React.createElement("div", { className: "profile-list" },
            state.profiles.map(p => React.createElement("div", { key: p.id },
                React.createElement("span", { className: "voice-avatar" },
                    React.createElement(Icon, { name: "voices" })),
                React.createElement("div", null,
                    React.createElement("strong", null, p.name),
                    React.createElement("small", null,
                        p.voice_label,
                        " \u00B7 ",
                        p.language)),
                React.createElement("span", { className: "mono" },
                    "Rate ",
                    p.rate,
                    " / Vol ",
                    p.volume))),
            !state.profiles.length && React.createElement("p", { className: "hint" }, "Inspect your installed voices, then create an explicit profile.")),
        React.createElement("h3", null, "Create a voice profile"),
        React.createElement("div", { className: "form-grid" },
            React.createElement("label", { className: "field-label" },
                "Installed voice",
                React.createElement("select", { value: selected, disabled: !isNative || busy, onChange: e => { setSelected(e.target.value); const v = voices.find(v => v.key === e.target.value); if (v)
                        setName(v.label); } },
                    React.createElement("option", { value: "" }, "Select an inspected voice"),
                    voices.map(v => React.createElement("option", { key: v.key, value: v.key },
                        v.label,
                        " \u2014 ",
                        v.language)))),
            React.createElement("label", { className: "field-label" },
                "Profile name",
                React.createElement("input", { value: name, disabled: !isNative, maxLength: 100, onChange: e => setName(e.target.value) })),
            React.createElement("label", { className: "field-label" },
                "SAPI rate: ",
                rate,
                React.createElement("input", { "aria-label": "Speech rate", type: "range", min: -10, max: 10, value: rate, disabled: !isNative, onChange: e => setRate(Number(e.target.value)) })),
            React.createElement("label", { className: "field-label" },
                "Render volume: ",
                volume,
                React.createElement("input", { "aria-label": "Render volume", type: "range", min: 1, max: 100, value: volume, disabled: !isNative, onChange: e => setVolume(Number(e.target.value)) }))),
        React.createElement("div", { className: "action-row" },
            React.createElement("button", { className: "button primary", disabled: !isNative || busy || !voice || !name.trim(), onClick: () => voice && act(async () => { onState(await studio.apply({ op: 'add_profile', expected_revision: state.project.revision, name, voice_key: voice.key, voice_label: voice.label, language: voice.language, rate, volume })); setName(''); }) },
                React.createElement(Icon, { name: "plus" }),
                "Create profile")),
        React.createElement("p", { className: "hint" }, "Profiles are immutable. Create a new profile to change render settings, then save a new line revision. SAPI voices establish local file generation\u2014not a guarantee of dramatic acting."));
}
