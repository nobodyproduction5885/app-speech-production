import {React} from '../runtime.js';
const paths = {
    wave: 'M3 10v4m4-7v10m5-14v18m5-15v12m4-9v6', script: 'M6 3h9l3 3v15H6zM9 10h6m-6 4h6m-6 4h4',
    takes: 'M5 8h14v13H5zM8 5h11M10 2h9M10 12l5 3-5 3z', export: 'M12 3v12m-4-8 4-4 4 4M4 14v7h16v-7',
    voices: 'M9 4a3 3 0 0 1 6 0v7a3 3 0 0 1-6 0zM6 10v1a6 6 0 0 0 12 0v-1m-6 7v4m-4 0h8',
    folder: 'M3 6h7l2 2h9v12H3z', plus: 'M12 5v14M5 12h14', play: 'm8 4 12 8-12 8z', pause: 'M8 4v16m8-16v16',
    check: 'm5 12 4 4L20 5', close: 'm6 6 12 12M18 6 6 18', arrow: 'M4 12h16m-6-6 6 6-6 6',
    shield: 'm12 2 9 4v6c0 5-9 10-9 10S3 17 3 12V6zM8 12l3 3 5-6', chevron: 'm8 4 8 8-8 8',
    stop: 'M5 5h14v14H5z', refresh: 'M20 7A9 9 0 1 0 21 14M20 2v6h-6', copy: 'M8 8h13v13H8zM3 16V3h13',
    headphones: 'M3 13v-1a9 9 0 0 1 18 0v1M3 12h4v9H3zm14 0h4v9h-4z', info: 'M12 11v6m0-10v1M22 12a10 10 0 1 1-20 0 10 10 0 0 1 20 0',
};
export function Icon({ name, size = 18 }) { return React.createElement("svg", { width: size, height: size, viewBox: "0 0 24 24", fill: "none", stroke: "currentColor", strokeWidth: "1.6", strokeLinecap: "round", strokeLinejoin: "round", "aria-hidden": "true" },
    React.createElement("path", { d: paths[name] || paths.info })); }
