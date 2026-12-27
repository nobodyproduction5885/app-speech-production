import {React} from './runtime.js';
import {ReactDOM} from './runtime.js';
const createRoot = ReactDOM.createRoot;
import App from './App.js';

const root = document.getElementById('root');
if (!root)
    throw new Error('Application mount is missing.');
createRoot(root).render(React.createElement(React.StrictMode, null,
    React.createElement(App, null)));
