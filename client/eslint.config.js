import js from '@eslint/js'
import globals from 'globals'
import reactHooks from 'eslint-plugin-react-hooks'
import reactRefresh from 'eslint-plugin-react-refresh'
import tseslint from 'typescript-eslint'
import { defineConfig, globalIgnores } from 'eslint/config'

export default defineConfig([globalIgnores(['dist', 'src/wasm/probe-world']), {
  files: ['**/*.{ts,tsx}'],
  extends: [
    js.configs.recommended,
    tseslint.configs.recommended,
    reactHooks.configs.flat.recommended,
    reactRefresh.configs.vite,
  ],
  languageOptions: {
    ecmaVersion: 2020,
    globals: globals.browser,
  },
  rules: {
    // Removing comments must not leave gaps: one blank line at most.
    'no-multiple-empty-lines': ['error', { max: 1, maxBOF: 0, maxEOF: 0 }],
    // Icons come through the barrel only, so every glyph keeps the icon-map variant.
    'no-restricted-imports': [
      'error',
      {
        patterns: [
          {
            group: ['@mui/icons-material', '@mui/icons-material/*'],
            message: "Import icons from 'components/icons' (icon-map.md), not @mui/icons-material.",
          },
        ],
      },
    ],
  },
}, {
  files: ['src/components/icons.ts'],
  rules: { 'no-restricted-imports': 'off' },
}])
