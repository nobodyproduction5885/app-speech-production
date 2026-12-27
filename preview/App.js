import {React} from './runtime.js';
const { useEffect, useState, useRef } = React;
import { studio, isNative, describeError } from './bridge.js';
import { counts, revisionOf, speakerOf } from './view-model.js';
import { Icon } from './components/Icon.js';
import { Dialog } from './components/Dialog.js';
import { ScriptPanel } from './features/ScriptPanel.js';
import { TakesPanel } from './features/TakesPanel.js';
import { ExportPanel } from './features/ExportPanel.js';
import { VoicesPanel } from './features/VoicesPanel.js';
export default function App() {
    const [state, setState] = useState(null);
    const [tab, setTab] = useState('script');
    const [lineId, setLineId] = useState('');
    const [busy, setBusy] = useState(isNative);
    const [generating, setGenerating] = useState(false);
    const [error, setError] = useState(null);
    const [notice, setNotice] = useState('');
    const [modal, setModal] = useState(null);
    const recoveredGeneration = useRef(false);
    const [batchReview, setBatchReview] = useState(false);
    const [title, setTitle] = useState('Untitled scene');
    const [folder, setFolder] = useState('speech-project-01');
    const [speaker, setSpeaker] = useState('Narrator');
    const [scene, setScene] = useState('Scene 1');
    const [input, setInput] = useState('');
    const [filter, setFilter] = useState('');
    useEffect(() => { let live = true; studio.initial().then(s => { if (live) {
        setState(s);
        const active = !!s?.jobs.some(j => j.status === 'running' || j.status === 'validating');
        recoveredGeneration.current = active;
        setGenerating(active);
    } }).catch(e => { if (live)
        setError(describeError(e)); }).finally(() => { if (live)
        setBusy(false); }); return () => { live = false; }; }, []);
    useEffect(() => { if (state && !state.lines.some(l => l.id === lineId))
        setLineId(state.lines[0]?.id || ''); }, [state, lineId]);
    useEffect(() => { if (!generating || !isNative)
        return; let live = true, pending = false; const timer = window.setInterval(() => { if (pending)
        return; pending = true; studio.snapshot().then(s => { if (live) {
        setState(s);
        if (recoveredGeneration.current && !s.jobs.some(j => j.status === 'running' || j.status === 'validating')) {
            recoveredGeneration.current = false;
            setGenerating(false);
        }
    } }).catch(e => { if (live)
        setError(describeError(e)); }).finally(() => { pending = false; }); }, 600); return () => { live = false; window.clearInterval(timer); }; }, [generating]);
    async function refresh() { if (isNative)
        setState(await studio.snapshot()); }
    function act(f) { if (busy || generating)
        return; setBusy(true); setError(null); setNotice(''); void f().catch(e => setError(describeError(e))).finally(() => setBusy(false)); }
    async function generate() { if (!state || !lineId)
        return; setGenerating(true); try {
        const plan = await studio.plan(lineId);
        await studio.generate(plan);
        await refresh();
        setTab('takes');
        setNotice('A new candidate take was retained. Listen before approving.');
    }
    finally {
        setGenerating(false);
        await refresh().catch(() => { });
    } }
    function openModal(m) { setModal(m); setError(null); if (m === 'backup')
        setFolder('speech-backup-01'); if (m === 'restore')
        setFolder('speech-restored-01'); if (m === 'new')
        setFolder('speech-project-01'); }
    const line = state?.lines.find(l => l.id === lineId);
    const n = state ? counts(state) : null;
    const props = state ? { state, busy: busy || generating, onState: setState, act } : null;
    const lines = state?.lines.filter(l => !filter || `${speakerOf(state, l.speaker_id)} ${revisionOf(state, l.id)?.text}`.toLowerCase().includes(filter.toLowerCase())) || [];
    return React.createElement("div", { className: "studio-shell" },
        React.createElement("aside", { className: "sidebar" },
            React.createElement("div", { className: "brand" },
                React.createElement("span", { className: "brand-icon" },
                    React.createElement(Icon, { name: "wave", size: 27 })),
                React.createElement("div", null,
                    "Speech",
                    React.createElement("span", null, "PRODUCTION"))),
            React.createElement("nav", { "aria-label": "Studio navigation" },
                ['script', 'takes', 'export'].map(t => React.createElement("button", { key: t, onClick: () => setTab(t), "aria-current": tab === t ? 'page' : undefined, className: tab === t ? 'active' : '' },
                    React.createElement(Icon, { name: t }),
                    React.createElement("span", null, t === 'script' ? 'Script' : t === 'takes' ? 'Takes' : 'Export'),
                    t === 'takes' && n && React.createElement("small", null, n.takes))),
                React.createElement("div", { className: "nav-divider" }),
                React.createElement("button", { onClick: () => setTab('voices'), className: tab === 'voices' ? 'active' : '', "aria-current": tab === 'voices' ? 'page' : undefined },
                    React.createElement(Icon, { name: "voices" }),
                    React.createElement("span", null, "Voices"))),
            React.createElement("div", { className: "sidebar-bottom" },
                React.createElement("div", { className: "local-indicator" },
                    React.createElement("i", null),
                    "Local workspace"),
                React.createElement("p", null,
                    "Originals stay yours.",
                    React.createElement("br", null),
                    "Approval stays explicit."),
                React.createElement("span", { className: "version" }, "0.1.0-alpha.1 \u00B7 Source candidate"))),
        React.createElement("main", null,
            React.createElement("header", { className: "topbar" },
                React.createElement("div", { className: "project-title" },
                    React.createElement("span", { className: "project-glyph" },
                        React.createElement(Icon, { name: "folder", size: 22 })),
                    React.createElement("div", null,
                        React.createElement("h1", null, state?.project.title || 'Speech Production'),
                        React.createElement("p", null, !isNative ? 'Synthetic read-only preview' : state ? `Project revision ${state.project.revision} · Saved locally` : 'Independent voice assets, ready for review'))),
                React.createElement("div", { className: "header-actions" }, state ? React.createElement(React.Fragment, null,
                    React.createElement("button", { className: "text-button", disabled: !isNative || busy || generating, onClick: () => openModal('backup') }, "Backup"),
                    React.createElement("button", { className: "button secondary small", disabled: !isNative || busy || generating, onClick: () => act(async () => { await studio.close(); setState(null); setNotice('Project closed. Original files are preserved.'); }) }, "Close project")) : React.createElement(React.Fragment, null,
                    React.createElement("button", { className: "button secondary small", disabled: !isNative || busy || generating, onClick: () => act(async () => setState(await studio.open())) },
                        React.createElement(Icon, { name: "folder" }),
                        "Open"),
                    React.createElement("button", { className: "button primary small", disabled: !isNative || busy || generating, onClick: () => openModal('new') },
                        React.createElement(Icon, { name: "plus" }),
                        "New project")))),
            !isNative && React.createElement("div", { className: "preview-banner" },
                React.createElement(Icon, { name: "info", size: 15 }),
                React.createElement("span", null, "INTERFACE PREVIEW"),
                React.createElement("p", null, "Synthetic example \u2022 read-only \u2022 no speech generation or project persistence")),
            error && React.createElement("div", { className: "feedback error", role: "alert" },
                React.createElement(Icon, { name: "info" }),
                React.createElement("div", null,
                    React.createElement("strong", null, error.code.replaceAll('_', ' ')),
                    React.createElement("p", null, error.message)),
                React.createElement("button", { className: "icon-button", onClick: () => setError(null), "aria-label": "Dismiss error" },
                    React.createElement(Icon, { name: "close" }))),
            notice && React.createElement("div", { className: "feedback success", role: "status" },
                React.createElement(Icon, { name: "check" }),
                React.createElement("p", null, notice),
                React.createElement("button", { className: "icon-button", onClick: () => setNotice(''), "aria-label": "Dismiss notice" },
                    React.createElement(Icon, { name: "close" }))),
            generating && React.createElement("div", { className: "feedback working", role: "status" },
                React.createElement("span", { className: "spinner" }),
                React.createElement("p", null, "Rendering the selected line locally. No audio will play automatically."),
                React.createElement("button", { className: "button secondary small", onClick: () => { void studio.cancel().then(() => setNotice('Cancellation requested; waiting for the worker to stop.')).catch(e => setError(describeError(e))); } }, "Cancel generation")),
            !state ? React.createElement("section", { className: "welcome" },
                React.createElement("div", { className: "welcome-mark" },
                    React.createElement(Icon, { name: "voices", size: 48 })),
                React.createElement("h2", null,
                    "Give every line",
                    React.createElement("br", null),
                    "the right voice."),
                React.createElement("p", null,
                    "Create a local project, bring in your script,",
                    React.createElement("br", null),
                    "and keep the takes worth using."),
                React.createElement("div", { className: "action-row" },
                    React.createElement("button", { className: "button primary", disabled: !isNative || busy || generating, onClick: () => openModal('new') },
                        React.createElement(Icon, { name: "plus" }),
                        "New project"),
                    React.createElement("button", { className: "button secondary", disabled: !isNative || busy || generating, onClick: () => act(async () => setState(await studio.open())) }, "Open project")),
                React.createElement("button", { className: "text-button", disabled: !isNative || busy || generating, onClick: () => openModal('restore') }, "Restore from a verified backup")) : React.createElement("div", { className: `workspace ${tab === 'export' || tab === 'voices' ? 'wide-view' : ''}` },
                (tab === 'script' || tab === 'takes') && React.createElement("aside", { className: "line-rail" },
                    React.createElement("div", { className: "rail-heading" },
                        React.createElement("div", null,
                            React.createElement("span", { className: "small-label" }, "Script"),
                            React.createElement("h2", null,
                                state.lines.length,
                                " spoken lines")),
                        React.createElement("button", { className: "icon-button", disabled: !isNative || busy || generating, "aria-label": "Add spoken lines", onClick: () => openModal('line') },
                            React.createElement(Icon, { name: "plus" }))),
                    React.createElement("input", { className: "line-search", "aria-label": "Filter script lines", placeholder: "Find a line or speaker", value: filter, onChange: e => setFilter(e.target.value) }),
                    React.createElement("div", { className: "line-list" },
                        lines.map(l => { const r = revisionOf(state, l.id); const selected = !!l.selected_take_id; return React.createElement("button", { key: l.id, className: `line-card ${lineId === l.id ? 'active' : ''}`, onClick: () => setLineId(l.id), "aria-pressed": lineId === l.id },
                            React.createElement("div", null,
                                React.createElement("span", { className: "line-number" }, String(l.position + 1).padStart(2, '0')),
                                React.createElement("strong", null, speakerOf(state, l.speaker_id)),
                                selected && React.createElement(Icon, { name: "check", size: 13 })),
                            React.createElement("p", null, r?.text),
                            React.createElement("small", null,
                                l.scene,
                                " \u00B7 ",
                                state.takes.filter(t => t.line_id === l.id).length,
                                " takes")); }),
                        !lines.length && React.createElement("p", { className: "hint rail-empty" }, filter ? 'No matching lines.' : 'Add or import your first lines.')),
                    React.createElement("div", { className: "rail-actions" },
                        React.createElement("button", { className: "text-button", disabled: !isNative || busy || generating || !lines.length || lines.length > 100, onClick: () => setBatchReview(true) },
                            "Generate filtered lines (",
                            lines.length,
                            ")"),
                        React.createElement("button", { className: "button secondary full", disabled: !isNative || busy || generating, onClick: () => openModal('line') },
                            React.createElement(Icon, { name: "plus" }),
                            "Add lines"),
                        React.createElement("button", { className: "text-button", disabled: !isNative || busy || generating, onClick: () => act(async () => setState(await studio.importScript(state.project.revision))) }, "Import script JSON"))),
                React.createElement("div", { className: "content-pane" },
                    props && tab === 'script' && React.createElement(React.Fragment, null,
                        React.createElement(ScriptPanel, { ...props, line: line, onGenerate: () => act(generate), onImport: () => line && act(async () => { await studio.importTake(state.project.revision, line.id, 'Owner-supplied recording. Review text association and permissions separately.'); await refresh(); setTab('takes'); }), onVoices: () => setTab('voices') }),
                        React.createElement("div", { className: "below-editor" },
                            React.createElement("div", null,
                                React.createElement("h3", null, "Keep the performance. Preserve the source."),
                                React.createElement("p", null,
                                    "Every generated or imported take keeps its own identity.",
                                    React.createElement("br", null),
                                    "Changing a line starts a new revision\u2014not a destructive overwrite.")),
                            React.createElement("button", { className: "text-button", onClick: () => setTab('takes') },
                                "Review takes",
                                React.createElement(Icon, { name: "arrow" })))),
                    props && tab === 'takes' && React.createElement(TakesPanel, { ...props, line: line }),
                    " ",
                    props && tab === 'export' && React.createElement(ExportPanel, { state: state, busy: busy || generating, act: act, onRefresh: refresh, notify: setNotice }),
                    " ",
                    props && tab === 'voices' && React.createElement(VoicesPanel, { ...props }))),
            React.createElement("footer", { className: "statusbar" },
                React.createElement("span", null,
                    React.createElement("i", { className: "dot positive" }),
                    isNative ? 'On this computer' : 'Browser preview only'),
                React.createElement("span", null, state ? `${n?.lines} lines · ${n?.takes} takes · ${n?.selected} selected` : 'No project open'),
                React.createElement("span", null, generating ? 'Generation active' : busy ? 'Working…' : 'No background generation'))),
        batchReview && state && React.createElement(Dialog, { title: "Review this local generation batch", onClose: () => setBatchReview(false) },
            React.createElement("p", { className: "dialog-description" },
                "Generate ",
                lines.length,
                " explicitly filtered lines using their saved voice profiles. All profiles must be assigned. Rendering stops on the first failure or cancellation; successful prior takes remain. No provider download or network call is made."),
            React.createElement("div", { className: "dialog-actions" },
                React.createElement("button", { className: "button secondary", onClick: () => setBatchReview(false) }, "Cancel"),
                React.createElement("button", { className: "button primary", disabled: busy, onClick: () => act(async () => { const ids = lines.map(l => l.id); setBatchReview(false); setGenerating(true); try {
                        const result = await studio.batch(state.project.revision, ids);
                        setNotice(`Batch ${result.status}: ${result.completed} of ${result.requested} lines. Review retained takes before approval.`);
                        await refresh();
                        setTab('takes');
                    }
                    finally {
                        setGenerating(false);
                        await refresh().catch(() => { });
                    } }) },
                    "Generate ",
                    lines.length,
                    " lines"))),
        modal && React.createElement(Dialog, { title: modal === 'new' ? 'Create a speech project' : modal === 'line' ? 'Add spoken lines' : modal === 'backup' ? 'Create a verified backup' : 'Restore to a new project folder', onClose: () => setModal(null) },
            modal === 'line' ? React.createElement(React.Fragment, null,
                React.createElement("p", { className: "dialog-description" }, "Each non-empty paragraph becomes a spoken line. Stage directions should be kept out of this field."),
                React.createElement("div", { className: "form-grid" },
                    React.createElement("label", { className: "field-label" },
                        "Speaker",
                        React.createElement("input", { autoFocus: true, value: speaker, onChange: e => setSpeaker(e.target.value), maxLength: 100 })),
                    React.createElement("label", { className: "field-label" },
                        "Scene",
                        React.createElement("input", { value: scene, onChange: e => setScene(e.target.value), maxLength: 120 }))),
                React.createElement("label", { className: "field-label" },
                    "Spoken lines",
                    React.createElement("textarea", { value: input, onChange: e => setInput(e.target.value), rows: 6, maxLength: 100000, placeholder: "Paste one spoken line per paragraph." }))) : React.createElement(React.Fragment, null,
                React.createElement("p", { className: "dialog-description" }, "A native folder picker will ask for the parent directory. The destination must be new; existing folders will not be overwritten."),
                modal === 'new' && React.createElement("label", { className: "field-label" },
                    "Project title",
                    React.createElement("input", { autoFocus: true, value: title, maxLength: 120, onChange: e => setTitle(e.target.value) })),
                React.createElement("label", { className: "field-label" },
                    "New folder name",
                    React.createElement("input", { value: folder, maxLength: 100, onChange: e => setFolder(e.target.value) }))),
            React.createElement("div", { className: "dialog-actions" },
                React.createElement("button", { className: "button secondary", onClick: () => setModal(null) }, "Cancel"),
                React.createElement("button", { className: "button primary", disabled: busy || (modal === 'line' ? !input.trim() || !speaker.trim() || !scene.trim() : !folder.trim()), onClick: () => act(async () => {
                        if (modal === 'new')
                            setState(await studio.create(folder, title, 'en-US'));
                        if (modal === 'restore')
                            setState(await studio.restore(folder));
                        if (modal === 'backup') {
                            await studio.backup(folder);
                            setNotice('Backup created and verified. It contains private text and recordings.');
                        }
                        if (modal === 'line' && state) {
                            setState(await studio.apply({ op: 'add_lines', expected_revision: state.project.revision, script: { schema_version: 'speech-script/0.1', lines: input.split(/\n+/).map(t => t.trim()).filter(Boolean).map(text => ({ speaker, scene, text, language: state.project.language })) } }));
                            setInput('');
                        }
                        setModal(null);
                    }) }, modal === 'line' ? 'Add lines' : 'Continue'))));
}
