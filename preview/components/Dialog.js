import {React} from '../runtime.js';
const { useEffect, useRef } = React;
import { Icon } from './Icon.js';
export function Dialog({ title, children, onClose }) {
    const ref = useRef(null);
    useEffect(() => { const el = ref.current; el?.showModal(); return () => el?.close(); }, []);
    return React.createElement("dialog", { ref: ref, onCancel: e => { e.preventDefault(); onClose(); }, "aria-label": title, className: "dialog" },
        React.createElement("header", null,
            React.createElement("h2", null, title),
            React.createElement("button", { className: "icon-button", "aria-label": "Close dialog", onClick: onClose },
                React.createElement(Icon, { name: "close" }))),
        children);
}
