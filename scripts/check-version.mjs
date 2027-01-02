import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const read = (rel) => fs.readFileSync(path.join(root, rel), "utf8");

const pkg = JSON.parse(read("package.json"));
const pkgLock = JSON.parse(read("package-lock.json"));
const tauriConf = JSON.parse(read("src-tauri/tauri.conf.json"));
const cargoToml = read("src-tauri/Cargo.toml");
const cargoLock = read("src-tauri/Cargo.lock");

const pkgSection = cargoToml.match(/^\[package\][\s\S]*?(?=^\[|\Z)/m)?.[0] ?? "";
const cargoVersion = pkgSection.match(/^version\s*=\s*"([^"]+)"/m)?.[1];
const cargoLockVersion = cargoLock.match(/\[\[package\]\]\s*\r?\nname = "starveil"\s*\r?\nversion = "([^"]+)"/)?.[1];

const versions = {
  "package.json": pkg.version,
  "package-lock.json": pkgLock.version,
  "package-lock root": pkgLock.packages?.[""]?.version,
  "src-tauri/Cargo.toml": cargoVersion,
  "src-tauri/Cargo.lock": cargoLockVersion,
  "src-tauri/tauri.conf.json": tauriConf.version,
};

const unique = new Set(Object.values(versions));
if (unique.size !== 1 || !pkg.version) {
  console.error("版本号不一致：", versions);
  process.exit(1);
}

const m = /^(\d+)\.(\d+)\.(\d+)(?:-beta\.(\d+))?$/.exec(pkg.version);
if (!m) {
  console.error(`版本号格式不合法：${pkg.version}`);
  process.exit(1);
}
if (Number(m[1]) >= 1) {
  console.error(`开发阶段禁止发布 1.0.0 及以上版本，当前为 ${pkg.version}`);
  process.exit(1);
}

const changelog = read("CHANGELOG.md");
if (!changelog.includes(`## v${pkg.version}`)) {
  console.error(`CHANGELOG.md 顶部缺少 v${pkg.version} 的更新公告`);
  process.exit(1);
}

const ref = process.env.GITHUB_REF_NAME || "";
if (ref.startsWith("v")) {
  const tagMajor = /^v(\d+)\./.exec(ref)?.[1];
  if (tagMajor !== undefined && Number(tagMajor) >= 1) {
    console.error(`开发阶段禁止打 >= 1.0.0 的标签：${ref}`);
    process.exit(1);
  }
  if (ref !== `v${pkg.version}`) {
    console.error(`标签 ${ref} 与 package.json 版本 v${pkg.version} 不一致`);
    process.exit(1);
  }
}

console.log(`版本检查通过：v${pkg.version}（开发阶段 0.x，严格低于 1.0.0）`);
