# 0035. Control-plane id format, new id prefixes, and two table changes

- Status: Proposed (accepted when the owner merges the pull request that adds this note)
- Date: 2026-12-21
- Deciders: owner
- Amends: `AGENTS.md` §11 (id prefixes), `docs/plan/16-platform-data-model-and-api.md` (core tables)

## Context

M1.1 creates the control-plane tables. `AGENTS.md` §11 requires prefixed, sortable ids, and every new prefix needs a decision note. Two tables also differ from plan section 16.

## Decision

1. **Id format:** `<prefix>_` followed by 26 lowercase Crockford base32 characters, encoding a UUIDv7.
   - The ids sort by creation time as text.
   - The database checks the format on every id column.
   - Encoding and checking live in `crates/domain/src/ids.rs`; generation is in `crates/db`.
2. **New prefixes:** `msg_` (chat message), `inv_` (invitation), `use_` (usage event). Already listed: `ws_`, `usr_`, `prj_`, `ses_`, `evt_`.
3. **`invitations` becomes a core table.** It holds the workspace, the email, the role and the inviter. The token is stored only as a hash. Expiry and acceptance are recorded. Plan section 16 lists "invite" under the Workspaces API but has no table for it.
4. **Builder sessions get the table name `builder_sessions`.** Plan section 16 calls them `sessions`, but that name already belongs to the sign-in sessions of decision 0027 (migration 0002). Renaming that table would be a contract change.

## Consequences

- **`AGENTS.md` §11** lists the new prefixes.
- **Plan section 16** carries an Amended line.
- **Two narrow SECURITY DEFINER lookups** come with this (migration 0004). Each returns one id: the user for a sign-in subject, and the workspace of a live invitation token. They let sign-in and invitation acceptance work before the request knows its user or workspace. Their behaviour is tested.

## Alternatives considered

| Alternative | Why not |
| --- | --- |
| Store UUIDs and add the prefix only in the API | Ids in the audit log and in logs would lose their type |
| ULIDs from a new crate | UUIDv7 gives the same ordering with the `uuid` crate already in the workspace |
