import animate from 'tailwindcss-animate';

/** @type {import('tailwindcss').Config} */
export default {
  darkMode: 'class',
  content: ['./index.html', './src/**/*.{js,ts,jsx,tsx}'],
  theme: {
    extend: {
      keyframes: {
        'slide-in-from-right': {
          '0%': { transform: 'translateX(100%)' },
          '100%': { transform: 'translateX(0)' },
        },
        'slide-out-to-right': {
          '0%': { transform: 'translateX(0)' },
          '100%': { transform: 'translateX(100%)' },
        },
        'fade-in': {
          '0%': { opacity: '0' },
          '100%': { opacity: '1' },
        },
        'fade-out': {
          '0%': { opacity: '1' },
          '100%': { opacity: '0' },
        },
        'slide-in-from-bottom': {
          '0%': { transform: 'translateY(6px)', opacity: '0' },
          '100%': { transform: 'translateY(0)', opacity: '1' },
        },
      },
      animation: {
        'slide-in-right': 'slide-in-from-right 0.22s ease-out',
        'slide-out-right': 'slide-out-to-right 0.18s ease-in',
        'fade-in': 'fade-in 0.14s ease-out',
        'fade-out': 'fade-out 0.14s ease-in',
        'slide-in-bottom': 'slide-in-from-bottom 0.18s ease-out',
      },
      colors: {
        primary: {
          DEFAULT: 'var(--color-primary)',
          foreground: 'var(--color-primary-foreground)',
          hover: 'var(--color-primary-hover)',
          active: 'var(--color-primary-active)',
          secondary: 'var(--color-primary-secondary)',
          soft: 'var(--color-primary-soft)',
        },
        canvas: 'var(--color-canvas)',
        shell: 'var(--color-shell)',
        sheet: 'var(--color-sheet)',
        surface: 'var(--color-card)',
        accent: '#525252',
        success: '#15803D',
        warning: '#B45309',
        danger: '#DC2626',
        gray: {
          50: '#FAFAFA',
          100: '#F5F5F5',
          200: '#E5E5E5',
          300: '#D4D4D4',
          400: '#A3A3A3',
          500: '#737373',
          600: '#525252',
          700: '#404040',
          800: '#171717',
          900: '#0A0A0A',
        },
      },
      borderRadius: {
        card: '12px',
        control: '10px',
        chip: '6px',
      },
      boxShadow: {
        card: '0 1px 2px rgba(0, 0, 0, 0.03)',
        soft: '0 1px 2px rgba(0, 0, 0, 0.06)',
        popover: '0 12px 32px rgba(0, 0, 0, 0.08), 0 1px 3px rgba(0, 0, 0, 0.04)',
      },
      fontFamily: {
        sans: [
          '-apple-system',
          'BlinkMacSystemFont',
          'Segoe UI',
          'PingFang SC',
          'Hiragino Sans GB',
          'Microsoft YaHei',
          'sans-serif',
        ],
        mono: ['JetBrains Mono', 'SFMono-Regular', 'Consolas', 'monospace'],
      },
    },
  },
  plugins: [animate],
};
