import { RouterProvider } from '@tanstack/react-router';
import { router } from './app/router';
import { LocaleProvider } from './shared/i18n/locale';

function App() {
  return (
    <LocaleProvider>
      <RouterProvider router={router} />
    </LocaleProvider>
  );
}

export default App;
