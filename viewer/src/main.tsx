import {StrictMode} from 'react';
import {createRoot} from 'react-dom/client';
import {renderMarkdown} from '@a2ui/markdown-it';
import {injectBasicCatalogStyles, setMarkdownRenderer} from '@a2ui/web_core/catalogs/basic/v1';
import App from './App';
import './styles.css';

injectBasicCatalogStyles();
setMarkdownRenderer(renderMarkdown);

createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
