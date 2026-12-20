## Summary

<!-- Briefly describe what this PR changes and why. -->

## Related Issue

Closes #

## Verification Checklist

- [ ] `npm.cmd run build` passes with zero TypeScript errors
- [ ] `npm.cmd test` (Vitest) passes
- [ ] `cargo test --lib` passes in `src-tauri/` (use a space-free `CARGO_TARGET_DIR` on MinGW-w64)
- [ ] **Security**: Zero plaintext tokens, API keys, cookies, or personal emails committed or stored in SQLite/JSON
- [ ] **Honest data**: No fabricated quota percentages for balance-only or unavailable APIs
- [ ] **License compliance**: No code copied from GPL/AGPL/unlicensed repositories; MIT notices updated in `THIRD_PARTY_NOTICES.md` if adding upstream code
- [ ] **Windows UI**: Verified on Windows 10/11 (note DPI scaling tested, e.g. 100% / 125% / 150%) if UI changed
