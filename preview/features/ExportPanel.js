import {React} from '../runtime.js';
const { useState } = React;
import { isNative, studio } from '../bridge.js';
import { counts, speakerOf, currentTake, hasReview } from '../view-model.js';
import { Icon } from '../components/Icon.js';
export function ExportPanel({ state, busy, onRefresh, act, notify }) {
    const [mode, setMode] = useState('review');
    const [profile, setProfile] = useState('pcm16-48k/v1');
    const [name, setName] = useState('speech-delivery-01');
    const [includeText, setIncludeText] = useState(false);
    const n = counts(state);
    return React.createElement("section", { className: "export-panel" },
        React.createElement("div", { className: "section-heading" },
            React.createElement("div", null,
                React.createElement("span", { className: "small-label" }, "Portable audio delivery"),
                React.createElement("h2", null, "Ready for the next scene")),
            React.createElement(Icon, { name: "export", size: 27 })),
        React.createElement("p", { className: "muted lead" }, "Ordinary WAVs. Explicit revisions. No running studio required."),
        React.createElement("div", { className: "export-summary" },
            React.createElement("div", null,
                React.createElement("strong", null,
                    n.selected,
                    React.createElement("small", null,
                        " / ",
                        n.lines)),
                React.createElement("span", null, "Selected lines")),
            React.createElement("div", null,
                React.createElement("strong", null, n.ready),
                React.createElement("span", null, "Delivery-reviewed")),
            React.createElement("div", null,
                React.createElement("strong", null,
                    "48 ",
                    React.createElement("small", null, "kHz")),
                React.createElement("span", null, "Common PCM profile"))),
        React.createElement("div", { className: "export-fields" },
            React.createElement("label", { className: "field-label" },
                "Export purpose",
                React.createElement("select", { value: mode, onChange: e => setMode(e.target.value) },
                    React.createElement("option", { value: "review" }, "Internal review \u2014 may be unapproved"),
                    React.createElement("option", { value: "delivery" }, "Delivery \u2014 requires listening + rights reviews"))),
            React.createElement("label", { className: "field-label" },
                "Audio profile",
                React.createElement("select", { value: profile, onChange: e => setProfile(e.target.value) },
                    React.createElement("option", { value: "pcm16-48k/v1" }, "48 kHz \u00B7 signed PCM16 WAV"),
                    React.createElement("option", { value: "original/v1" }, "Original format \u00B7 consumer support may vary"))),
            React.createElement("label", { className: "field-label" },
                "New export folder",
                React.createElement("input", { value: name, onChange: e => setName(e.target.value), maxLength: 100 })),
            React.createElement("label", { className: "checkbox-label" },
                React.createElement("input", { type: "checkbox", checked: includeText, onChange: e => setIncludeText(e.target.checked) }),
                "Include original spoken text in the manifest")),
        React.createElement("div", { className: "export-list" },
            React.createElement("h3", null, "Selection check"),
            state.lines.map(l => { const t = state.takes.find(t => t.id === l.selected_take_id); let status = !t ? 'No selected take' : !currentTake(state, t) ? 'Historical take' : mode === 'delivery' && (!hasReview(state, t, 'listening') || !hasReview(state, t, 'rights')) ? 'Review required' : 'Selected'; return React.createElement("div", { key: l.id },
                React.createElement("span", { className: "mono" }, String(l.position + 1).padStart(2, '0')),
                React.createElement("strong", null, speakerOf(state, l.speaker_id)),
                React.createElement("span", { className: status === 'Selected' ? 'positive-text' : 'muted' }, status)); }),
            !state.lines.length && React.createElement("p", { className: "hint" }, "Add lines and select takes before export.")),
        React.createElement("div", { className: "notice" },
            React.createElement(Icon, { name: "shield" }),
            React.createElement("span", null, "Original recordings remain untouched. Conversion produces a separately verified derivative. Existing folders are never overwritten.")),
        React.createElement("div", { className: "action-row" },
            React.createElement("button", { className: "button secondary", disabled: !isNative || busy, onClick: () => act(async () => { await studio.verify(); notify('All referenced project audio passed verification.'); }) }, "Verify originals"),
            React.createElement("button", { className: "button primary", disabled: !isNative || busy || !name.trim() || n.selected !== n.lines || !n.lines || (mode === 'delivery' && n.ready !== n.lines), onClick: () => act(async () => { const result = await studio.export(state.project.revision, name, mode, profile, includeText); await onRefresh(); const v = result; notify(v.recorded_in_project === false ? v.warning || 'Export exists, but the project record could not be saved.' : 'Audio exported and independently verified.'); }) },
                React.createElement(Icon, { name: "export" }),
                "Choose destination & export")));
}
