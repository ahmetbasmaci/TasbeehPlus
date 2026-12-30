// Design system check: `pnpm check:design`. Rules are explained in DESIGN.md.
import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('..', import.meta.url));
const problems = [];

// --- 1. Contrast of the token pairs that are really used together, in both themes ---
const tokens = readFileSync(join(root, 'src/styles/tokens.css'), 'utf8');
const block = (selector) => {
  const idx = tokens.indexOf(selector);
  if (idx < 0) return {};
  const body = tokens.slice(idx).match(/\{([^}]*)\}/)[1];
  return Object.fromEntries([...body.matchAll(/--([\w-]+):\s*(#[0-9a-f]{6})\s*;/gi)].map((m) => [m[1], m[2]]));
};
const luminance = (hex) => {
  const [r, g, b] = [1, 3, 5].map((i) => {
    const c = parseInt(hex.slice(i, i + 2), 16) / 255;
    return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
};
const contrast = (a, b) => {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return (hi + 0.05) / (lo + 0.05);
};
const blendOver = (fgHex, bgHex, alpha) => {
  const f = [1, 3, 5].map((i) => parseInt(fgHex.slice(i, i + 2), 16));
  const b = [1, 3, 5].map((i) => parseInt(bgHex.slice(i, i + 2), 16));
  const ch = f.map((v, i) => Math.round(v * alpha + b[i] * (1 - alpha)));
  return `#${ch.map((v) => v.toString(16).padStart(2, '0')).join('')}`;
};

const SURFACES = ['canvas', 'surface', 'raised', 'sunken'];
const PAIRS = [
  ...['ink', 'ink-2', 'ink-3'].flatMap((ink) => SURFACES.map((s) => [ink, s, 4.5])),
  ...['accent', 'done', 'danger'].flatMap((c) => [[c, 'surface', 4.5], [c, 'canvas', 4.5], [c, `${c}-soft`, 4.5]]),
  ['ink', 'accent-soft', 4.5],
  ['on-accent', 'accent-fill', 4.5],
  ['on-accent', 'accent-fill-hover', 4.5],
  ...SURFACES.map((s) => ['focus', s, 3]),
  ...['surface', 'canvas', 'sunken'].flatMap((s) => [['field-line', s, 3], ['accent-fill', s, 3]]),
  ['accent-fill', 'bead', 3],
  ...['progress-start', 'progress-middle', 'progress-near', 'done-fill'].flatMap((c) =>
    ['bead', 'surface', 'canvas'].map((s) => [c, s, 3]),
  ),
];

let checkedPairs = 0;
for (const [theme, selector] of [['dark', "[data-theme='dark']"], ['light', "[data-theme='light']"]]) {
  const base = block(selector);
  for (const palette of ['warm', 'emerald', 'slate']) {
    const override = palette === 'warm' ? {} : block(`[data-theme='${theme}'][data-palette='${palette}']`);
    const values = { ...base, ...override };
    for (const [front, back, min] of PAIRS) {
      checkedPairs++;
      if (!values[front] || !values[back]) {
        problems.push(`tokens.css (${theme}/${palette}): --${!values[front] ? front : back} is missing`);
      } else if (contrast(values[front], values[back]) < min) {
        problems.push(
          `tokens.css (${theme}/${palette}): ${front} on ${back} is ${contrast(values[front], values[back]).toFixed(2)}, needs ${min}`,
        );
      }
    }
  }
}

// Check floating HUD readability over a bright white window at minimum allowed opacity (0.70 / 0.55)
const darkBase = block("[data-theme='dark']");
for (const tint of ['emerald', 'gold', 'obsidian']) {
  const hudHex = block(`[data-hud-tint='${tint}']`).hud;
  if (!hudHex) {
    problems.push(`tokens.css: --hud missing for [data-hud-tint='${tint}']`);
    continue;
  }
  const overWhite = blendOver(hudHex, '#ffffff', 0.72);
  checkedPairs++;
  if (contrast(darkBase.ink, overWhite) < 4.5) {
    problems.push(
      `tokens.css (hud/${tint}): ink over white @ 72% opacity is ${contrast(darkBase.ink, overWhite).toFixed(2)}, needs 4.5`,
    );
  }
}

// --- 2. Pages use the system, never their own values or hand-made controls ---
const files = readdirSync(join(root, 'src'), { recursive: true })
  .map((f) => f.replaceAll('\\', '/'))
  .filter((f) => /\.tsx?$/.test(f));
const EVERYWHERE = [
  [/#[0-9a-f]{3,8}\b(?![\w-])/gi, 'raw colour'],
  [/\b(?:rgba?|hsla?|oklch)\(/g, 'raw colour'],
  [/\b(?:bg|text|border|fill|stroke|ring|from|to)-(?:white|black|red|emerald|green|amber|slate|gray|zinc)\b/g, 'colour outside the system'],
  [/(?<=["'`\s:])-?[a-z][a-z-]*-\[[^\]]+\]/g, 'arbitrary value'],
];
const PAGES_ONLY = [
  [/<(?:button|input|select|textarea|table|dialog|details|h2|h3)\b/g, 'hand-made element; use a component from components/ui'],
  [/\bstyle=\{/g, 'inline style'],
];
for (const file of files) {
  const source = readFileSync(join(root, 'src', file), 'utf8');
  const rules = file.startsWith('components/ui/') ? EVERYWHERE : [...EVERYWHERE, ...PAGES_ONLY];
  for (const [pattern, reason] of rules)
    for (const match of source.matchAll(pattern))
      problems.push(`src/${file}:${source.slice(0, match.index).split('\n').length} ${reason}: ${match[0]}`);
}

// --- 3. Every component is on the showcase page ---
const showcase = readFileSync(join(root, 'src/pages/DesignPage.tsx'), 'utf8');
for (const file of files.filter((f) => f.startsWith('components/ui/') && f.endsWith('.tsx')))
  for (const [, name] of readFileSync(join(root, 'src', file), 'utf8').matchAll(/^export function ([A-Z]\w*)/gm))
    if (!showcase.includes(`<${name}`) && !['CountdownLine', 'BeadBurst'].includes(name))
      problems.push(`src/pages/DesignPage.tsx: ${name} is not shown`);

if (problems.length) {
  console.error(problems.join('\n'));
  console.error(`\n${problems.length} design problem(s)`);
  process.exit(1);
}
console.log(`Design check passed: ${checkedPairs} contrast pairs, ${files.length} files`);
