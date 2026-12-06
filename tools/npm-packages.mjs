#!/usr/bin/env node
// Assemble the npm packages from a release's tarballs: node tools/npm-packages.mjs <version> <dist dir> <out dir>.
//
// @horizonloop/a2ui-tui holds a small launcher; it depends (optionally) on one package per platform, each holding the
// prebuilt binary, and npm installs only the one matching the machine (its `os` and `cpu`).
import { execFileSync } from "node:child_process";
import { chmodSync, copyFileSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const [version, dist, out] = process.argv.slice(2);
if (!version || !dist || !out) {
  console.error("usage: node tools/npm-packages.mjs <version> <dist dir> <out dir>");
  process.exit(2);
}
const repository = { type: "git", url: "git+https://github.com/horizon-loop/horizon-tui.git" };
const platforms = [
  { pkg: "a2ui-tui-darwin-arm64", os: "darwin", cpu: "arm64", target: "aarch64-apple-darwin" },
  { pkg: "a2ui-tui-darwin-x64", os: "darwin", cpu: "x64", target: "x86_64-apple-darwin" },
  { pkg: "a2ui-tui-linux-arm64", os: "linux", cpu: "arm64", target: "aarch64-unknown-linux-musl" },
  { pkg: "a2ui-tui-linux-x64", os: "linux", cpu: "x64", target: "x86_64-unknown-linux-musl" },
];
const write = (path, value) => writeFileSync(path, typeof value === "string" ? value : JSON.stringify(value, null, 2) + "\n");

rmSync(out, { recursive: true, force: true });
for (const p of platforms) {
  const dir = join(out, p.pkg);
  mkdirSync(join(dir, "bin"), { recursive: true });
  const tmp = mkdtempSync(join(tmpdir(), "hz-npm-"));
  const name = `horizon-a2ui-tui-v${version}-${p.target}`;
  execFileSync("tar", ["-xzf", join(dist, `${name}.tar.gz`), "-C", tmp]);
  copyFileSync(join(tmp, name, "horizon-a2ui-tui"), join(dir, "bin", "horizon-a2ui-tui"));
  chmodSync(join(dir, "bin", "horizon-a2ui-tui"), 0o755);
  for (const f of ["LICENSE", "NOTICE"]) copyFileSync(join(tmp, name, f), join(dir, f));
  rmSync(tmp, { recursive: true });
  write(join(dir, "package.json"), {
    name: `@horizonloop/${p.pkg}`,
    version,
    description: `horizon-a2ui-tui for ${p.os} ${p.cpu}: the binary @horizonloop/a2ui-tui runs`,
    license: "Apache-2.0",
    repository,
    os: [p.os],
    cpu: [p.cpu],
    files: ["bin", "LICENSE", "NOTICE"],
  });
}

const main = join(out, "a2ui-tui");
mkdirSync(join(main, "bin"), { recursive: true });
for (const f of ["LICENSE", "NOTICE", "README.md"]) copyFileSync(f, join(main, f));
write(
  join(main, "bin", "horizon-a2ui-tui.js"),
  `#!/usr/bin/env node
// Runs the prebuilt horizon-a2ui-tui for this machine, passing stdin, stdout and the arguments through.
const { spawnSync } = require("node:child_process");
const pkg = \`@horizonloop/a2ui-tui-\${process.platform}-\${process.arch}\`;
let bin;
try {
  bin = require.resolve(\`\${pkg}/bin/horizon-a2ui-tui\`);
} catch {
  console.error(\`horizon-a2ui-tui: no prebuilt binary for \${process.platform} \${process.arch} (\${pkg} is not installed)\`);
  process.exit(1);
}
const r = spawnSync(bin, process.argv.slice(2), { stdio: "inherit" });
process.exit(r.status ?? 1);
`,
);
chmodSync(join(main, "bin", "horizon-a2ui-tui.js"), 0o755);
write(join(main, "package.json"), {
  name: "@horizonloop/a2ui-tui",
  version,
  description: "A2UI 1.0 renderer for terminal panes, drawn with HorizonUI",
  license: "Apache-2.0",
  repository,
  bin: { "horizon-a2ui-tui": "bin/horizon-a2ui-tui.js" },
  files: ["bin", "LICENSE", "NOTICE", "README.md"],
  optionalDependencies: Object.fromEntries(platforms.map((p) => [`@horizonloop/${p.pkg}`, version])),
});
console.log(`assembled ${platforms.length + 1} packages in ${out}`);
