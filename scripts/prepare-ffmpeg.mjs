// Kopiuje ffmpeg z PATH (exe, biblioteki DLL i licencję) do src-tauri/ffmpeg,
// skąd trafia do instalatora.
import { cpSync, existsSync, mkdirSync, readdirSync, rmSync } from "node:fs";
import { delimiter, dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const target = join(dirname(fileURLToPath(import.meta.url)), "..", "src-tauri", "ffmpeg");
const bin = (process.env.PATH ?? "")
  .split(delimiter)
  .find((dir) => dir && existsSync(join(dir, "ffmpeg.exe")));
if (!bin) {
  console.error("Nie znaleziono ffmpeg.exe w PATH.");
  process.exit(1);
}
const license = join(bin, "..", "LICENSE.txt");
if (!existsSync(license)) {
  console.error(`Brak licencji ffmpeg: ${license}`);
  process.exit(1);
}

rmSync(target, { recursive: true, force: true });
mkdirSync(target);
// ffplay i ffprobe nie są używane przez aplikację.
const files = readdirSync(bin).filter((name) => name === "ffmpeg.exe" || name.endsWith(".dll"));
for (const name of files) cpSync(join(bin, name), join(target, name));
cpSync(license, join(target, "LICENSE.txt"));
console.log(`Skopiowano ffmpeg z ${bin} (${files.length} plików).`);
