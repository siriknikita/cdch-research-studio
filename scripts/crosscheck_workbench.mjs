// Cross-check the Studio's CDCH comparison against the original CDCH Workbench.
//
// Extracts the CDCH and metric code of the Workbench's "CDCH difference" screen
// verbatim from the Workbench HTML file, runs it on raw RGBA pixels, and compares the
// results with the JSON printed by `cargo run -p studio-core --example cdch_compare`.
//
// node scripts/crosscheck_workbench.mjs WORKBENCH.html A.rgba B.rgba WIDTH HEIGHT STUDIO.json [STEP]
//
// *.rgba are raw 8-bit RGBA buffers of the decoded images (any decoder; PNG is lossless).
// The Workbench draws each image onto a 256 x 256 canvas; for 256 x 256 inputs that is
// the identity, so only such inputs are compared here.
import fs from 'node:fs';
import vm from 'node:vm';

const [html, aPath, bPath, w, h, studioPath, stepArg] = process.argv.slice(2);
const step = Number(stepArg ?? 1);
const W = Number(w), H = Number(h);
if (W !== 256 || H !== 256) throw Error('the Workbench protocol resizes to 256 x 256; use 256 x 256 inputs');

const src = fs.readFileSync(html, 'utf8');
const start = src.indexOf('function cdch(pixels,step,cx,cy)');
const end = src.indexOf('function drawMap(', start);
if (start < 0 || end < 0) throw Error('Workbench cdch() not found');
const cdchSrc = src.slice(start, end);
const runStart = src.indexOf("const A=cdch(a.pixels,step,...center)");
const runEnd = src.indexOf('const byInt=', runStart);
if (runStart < 0 || runEnd < 0) throw Error('Workbench metric loop not found');
const metricSrc = src.slice(runStart, runEnd);

const ctx = { n: 256, Math, Float32Array, Float64Array, Uint32Array, result: null };
vm.createContext(ctx);
vm.runInContext(
  `${cdchSrc}
   function run(aPixels, bPixels, step, center) {
     const a = {pixels: aPixels, original: [256, 256]}, bimg = {pixels: bPixels, original: [256, 256]};
     ${metricSrc}
     return {A, B, stats, byAngle, byIntensity};
   }`, ctx);
const center = [128, 128]; // Workbench option "centre of each image" (= w // 2 for 256)
const res = ctx.run(new Uint8Array(fs.readFileSync(aPath)), new Uint8Array(fs.readFileSync(bPath)), step, center);
const studio = JSON.parse(fs.readFileSync(studioPath, 'utf8'));

let maxMatrixDiff = 0, cells = 0;
for (const [js, rust] of [[res.A, studio.A], [res.B, studio.B]]) {
  js.forEach((row, i) => row.forEach((v, b) => {
    maxMatrixDiff = Math.max(maxMatrixDiff, Math.abs(v - rust[i * 256 + b]));
    cells++;
  }));
}
const rel = (x, y) => Math.abs(x - y) / Math.max(Math.abs(y), 1e-300);
const report = {
  workbench: {mae: res.stats.mae, rmse: res.stats.rmse, maxAbs: res.stats.maxAbs,
    nonzeroFraction: res.stats.nonzeroFraction, positiveFraction: res.stats.positiveFraction,
    negativeFraction: res.stats.negativeFraction},
  studio: {mae: studio.mae, rmse: studio.rmse, maxAbs: studio.maxAbs,
    nonzeroFraction: studio.nonzeroFraction, positiveFraction: studio.positiveFraction,
    negativeFraction: studio.negativeFraction},
  studioCenter: studio.center,
  matrixCellsCompared: cells,
  maxAbsMatrixDifference: maxMatrixDiff,
  maxAbsByAngleDifference: Math.max(...res.byAngle.map((v, i) => Math.abs(v - studio.byAngle[i]))),
  maxRelativeMetricDifference: Math.max(...['mae', 'rmse', 'maxAbs'].map(k => rel(res.stats[k], studio[k]))),
};
console.log(JSON.stringify(report, null, 2));
// Float32 storage in the Workbench bounds the difference by 2^-24 relative per value.
const ok = maxMatrixDiff <= 6e-8 && report.maxRelativeMetricDifference < 1e-5
  && res.stats.nonzeroFraction === studio.nonzeroFraction;
console.log(ok ? 'CROSSCHECK_OK' : 'CROSSCHECK_DIFFERENCES');
process.exit(ok ? 0 : 1);
