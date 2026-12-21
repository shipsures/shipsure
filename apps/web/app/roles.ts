// Role names as people read them, in the page's language.
import type { RoleName } from "@/lib/api";
import { type Locale, type MessageKey, t } from "@/lib/i18n";

const KEYS: Record<RoleName, MessageKey> = {
  owner: "roleOwner",
  editor: "roleEditor",
  viewer: "roleViewer",
};

export const ROLE_NAMES: readonly RoleName[] = ["viewer", "editor", "owner"];

export function roleLabel(locale: Locale, role: RoleName): string {
  return t(locale, KEYS[role]);
}
