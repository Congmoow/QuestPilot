import { RouterProvider } from '@tanstack/react-router';
import { getLocale, getTheme, setLocale, setTheme } from './api';
import { router } from './app/router';
import ErrorBoundary from './components/ErrorBoundary';
import { LocaleProvider } from './shared/i18n/locale';
import { ThemeProvider } from './shared/theme/ThemeProvider';

function App() {
  return (
    <ErrorBoundary>
      <LocaleProvider loadLocale={getLocale} saveLocale={setLocale}>
        <ThemeProvider loadTheme={getTheme} saveTheme={setTheme}>
          <RouterProvider router={router} />
        </ThemeProvider>
      </LocaleProvider>
    </ErrorBoundary>
  );
}

export default App;
