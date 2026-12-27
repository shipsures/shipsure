// The backend lockfile names the platform SDK by its git source (pinned to
// a commit). In the sandbox, Cargo patches the SDK to the image's copy and
// rewrites that entry without a source, so every saved change would carry
// a lockfile that `cargo build --locked` refuses outside the sandbox. Before
// a change is saved, the entry gets back the source it had in the last
// commit. Nothing else in the file changes.

import { readFile, writeFile } from "node:fs/promises";
import { join } from "node:path";

import type { Git } from "./git.js";

export const LOCKFILE = "backend/Cargo.lock";

const ENTRY =
  /(\[\[package\]\]\nname = "shipsure-sdk"\nversion = "[^"\n]+"\n)(source = "[^"\n]+"\n)?/;

/** `current` with the SDK entry's source line from `head`, when it lost it. */
export function keepSdkSource(head: string, current: string): string {
  const source = ENTRY.exec(head)?.[2];
  const now = ENTRY.exec(current);
  if (source === undefined || now === null || now[2] !== undefined) return current;
  return current.replace(ENTRY, `$1${source}`);
}

/** Apply `keepSdkSource` to the working lockfile, if both versions exist. */
export async function restoreSdkSource(git: Git, root: string): Promise<void> {
  const head = await git(["show", `HEAD:${LOCKFILE}`], root);
  if (head.code !== 0) return;
  const path = join(root, LOCKFILE);
  let current: string;
  try {
    current = await readFile(path, "utf8");
  } catch {
    return;
  }
  const fixed = keepSdkSource(head.stdout, current);
  if (fixed !== current) await writeFile(path, fixed);
}
