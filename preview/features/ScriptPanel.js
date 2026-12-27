import {React} from '../runtime.js';
const { useEffect, useState } = React;
import { isNative, studio } from '../bridge.js';
import { revisionOf, speakerOf } from '../view-model.js';
import { Icon } from '../components/Icon.js';
export function ScriptPanel({ state, line, busy, onState, onGenerate, onImport, onVoices, act }) {
    const revision = line ? revisionOf(state, line.id) : undefined;
    const [text, setText] = useState('');
    const [prepared, setPrepared] = useState('');
    const [profile, setProfile] = useState('');
    const [language, setLanguage] = useState('en-US');
    const [showPreparation, setShowPreparation] = useState(false);
    useEffect(() => { setText(revision?.text || ''); setPrepared(revision?.prepared_text || ''); setProfile(revision?.profile_id || ''); setLanguage(revision?.language || 'en-US'); }, [revision?.id]);
    if (!line || !revision)
        return React.createElement("div", { className: "empty-inner" },
            React.createElement(Icon, { name: "script", size: 36 }),
            React.createElement("h2", null, "Your script starts here"),
            React.createElement("p", null, "Add a spoken line or import a speech-script/0.1 JSON file."));
    const changed = text !== revision.text || prepared !== revision.prepared_text || profile !== (revision.profile_id || '') || language !== revision.language;
    return React.createElement("section", { className: "script-editor" },
        React.createElement("div", { className: "section-heading" },
            React.createElement("div", null,
                React.createElement("span", { className: "small-label" },
                    "Line ",
                    String(line.position + 1).padStart(2, '0'),
                    " \u00B7 ",
                    line.scene),
                React.createElement("h2", null, speakerOf(state, line.speaker_id))),
            React.createElement("span", { className: "status-tag" }, revision.source ? 'Imported source' : 'Standalone script')),
        React.createElement("label", { className: "field-label", htmlFor: "spoken-text" }, "Original spoken text"),
        React.createElement("textarea", { id: "spoken-text", className: "script-text", value: text, readOnly: !isNative, maxLength: 4000, onChange: e => { setText(e.target.value); if (prepared === text)
                setPrepared(e.target.value); } }),
        React.createElement("div", { className: "editor-meta" },
            React.createElement("span", null,
                text.length,
                " characters"),
            React.createElement("span", null, changed ? 'Unsaved draft — generation uses the last saved revision' : isNative ? 'Revision saved in project' : 'Read-only example, not a saved project')),
        React.createElement("div", { className: "voice-strip" },
            React.createElement("div", { className: "voice-avatar" },
                React.createElement(Icon, { name: "voices", size: 25 })),
            React.createElement("label", null,
                "Voice profile",
                React.createElement("select", { "aria-label": "Line voice profile", disabled: !isNative || busy, value: profile, onChange: e => setProfile(e.target.value) },
                    React.createElement("option", { value: "" }, "Choose a voice profile"),
                    state.profiles.map(p => React.createElement("option", { key: p.id, value: p.id }, p.name)))),
            React.createElement("button", { className: "text-button", onClick: onVoices },
                "Manage voices",
                React.createElement(Icon, { name: "arrow", size: 16 }))),
        React.createElement("button", { className: "disclosure", onClick: () => setShowPreparation(v => !v), "aria-expanded": showPreparation },
            React.createElement(Icon, { name: "chevron", size: 13 }),
            showPreparation ? 'Hide' : 'Show',
            " pronunciation preparation"),
        showPreparation && React.createElement("div", { className: "preparation" },
            React.createElement("label", { className: "field-label", htmlFor: "prepared-text" }, "Effective synthesis text"),
            React.createElement("textarea", { id: "prepared-text", value: prepared, maxLength: 4000, readOnly: !isNative, onChange: e => setPrepared(e.target.value) }),
            React.createElement("label", { className: "field-label" },
                "Language tag",
                React.createElement("input", { value: language, readOnly: !isNative, maxLength: 35, onChange: e => setLanguage(e.target.value) })),
            React.createElement("p", { className: "hint" }, "Original wording stays intact. Changes create a new revision and clear the current selection.")),
        React.createElement("div", { className: "action-row" },
            React.createElement("button", { className: "button secondary", disabled: !isNative || busy || !changed || !text.trim() || !prepared.trim(), onClick: () => act(async () => onState(await studio.apply({ op: 'revise_line', expected_revision: state.project.revision, line_id: line.id, text, prepared_text: prepared, language, profile_id: profile || null }))) }, "Save revision"),
            React.createElement("button", { className: "button secondary", disabled: !isNative || busy, onClick: onImport },
                React.createElement(Icon, { name: "folder" }),
                "Import take"),
            React.createElement("button", { className: "button primary", disabled: !isNative || busy || changed || !revision.profile_id, onClick: onGenerate },
                React.createElement(Icon, { name: "wave" }),
                "Generate take")),
        !isNative && React.createElement("div", { className: "notice" },
            React.createElement(Icon, { name: "info" }),
            React.createElement("span", null, "This browser preview does not generate or save audio. Native project controls become available in the Windows build.")),
        isNative && !state.profiles.length && React.createElement("p", { className: "hint" }, "Add an installed voice in Manage voices, then assign it to this line."));
}
