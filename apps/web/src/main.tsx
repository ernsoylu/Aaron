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
import { MantineProvider, createTheme, type CSSVariablesResolver } from '@mantine/core';
import '@mantine/core/styles.css';
import './app.css';
import { AaronWorkbench } from './App';

/**
 * Colour tokens. Components use Mantine variables (`var(--mantine-color-…)`),
 * never hex. Status hues are darkened past Mantine's defaults so that both
 * coloured text on the gray-0/1 panels and white text on a filled badge or
 * button reach WCAG AA (≥ 4.5:1); stock green/orange cannot at any shade.
 */
const theme = createTheme({ primaryShade: 8 });

/** [filled / text, hover and light-variant text] per status hue. */
const STATUS: Record<string, [string, string]> = {
  blue: ['#1971c2', '#1864ab'],
  green: ['#237a36', '#1d6a2e'],
  red: ['#c92a2a', '#b02525'],
  orange: ['#b8420a', '#9f3908'],
};

const resolver: CSSVariablesResolver = () => ({
  variables: {},
  light: {
    '--mantine-color-dimmed': '#5c636a', // 5.4:1 on gray-1, still a step below body text
    '--mantine-color-placeholder': '#6f767e', // 4.6:1 on white
    ...Object.fromEntries(
      Object.entries(STATUS).flatMap(([hue, [base, dark]]) => [
        [`--mantine-color-${hue}-filled`, base],
        [`--mantine-color-${hue}-filled-hover`, dark],
        [`--mantine-color-${hue}-text`, base],
        [`--mantine-color-${hue}-light-color`, dark],
      ])
    ),
  },
  dark: {},
});

const container = document.getElementById('root');
if (!container) {
  throw new Error('Root element #root not found — check index.html');
}

createRoot(container).render(
  <MantineProvider theme={theme} cssVariablesResolver={resolver}>
    <AaronWorkbench />
  </MantineProvider>
);
