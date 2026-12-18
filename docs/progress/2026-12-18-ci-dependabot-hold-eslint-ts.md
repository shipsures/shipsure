# Dependabot: hold ESLint at 9 and TypeScript below 6.1

- Done: Dependabot ignores ESLint 10+ and TypeScript 6.1+ for now. `eslint-config-next` 16.5.3 supports only ESLint 9 and TypeScript below 6.1, so PR #22 (ESLint 10, TypeScript 7.0) failed the `js` check. Lift the holds when `eslint-config-next` supports newer versions.
- Other npm updates still arrive weekly.
