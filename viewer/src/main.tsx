import {StrictMode} from 'react';
import {createRoot} from 'react-dom/client';
import {injectBasicCatalogStyles} from '@a2ui/web_core/catalogs/basic/v1';
import 'katex/dist/katex.min.css';
import App from './App';
import './styles.css';

injectBasicCatalogStyles();

createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
