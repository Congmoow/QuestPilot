import { RouterProvider } from '@tanstack/react-router';
import { router } from './app/router';
import ErrorBoundary from './components/ErrorBoundary';
import { LocaleProvider } from './shared/i18n/locale';

function App() {
  return (
    <ErrorBoundary>
      <LocaleProvider>
        <RouterProvider router={router} />
      </LocaleProvider>
    </ErrorBoundary>
  );
}

export default App;
