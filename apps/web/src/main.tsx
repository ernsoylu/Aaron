/**
 * Aaron Workbench — React entry point (T04 P0 prototype).
 *
 * Mounts the top-level application with MantineProvider.
 * React.StrictMode is intentionally omitted: react-dock@0.2.4 uses the
 * deprecated `componentWillReceiveProps` lifecycle method which emits
 * spurious warnings under StrictMode and would pollute the console-error
 * check in F04 (ARN-UI-001.01).
 *
 * Requirements: ARN-UI-001.
 */
import { createRoot } from 'react-dom/client';
import { MantineProvider } from '@mantine/core';
import '@mantine/core/styles.css';
import { AaronWorkbench } from './App';

const container = document.getElementById('root');
if (!container) {
  throw new Error('Root element #root not found — check index.html');
}

createRoot(container).render(
  <MantineProvider>
    <AaronWorkbench />
  </MantineProvider>
);
