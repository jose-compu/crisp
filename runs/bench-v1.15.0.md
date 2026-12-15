Cloning into '/agent/repos/crisp/../lacan-scan-bench'...
Note: switching to '1be47dffc21040d11a417b5bdb39900f3384c66f'.

You are in 'detached HEAD' state. You can look around, make experimental
changes and commit them, and you can discard any commits you make in this
state without impacting any branches by switching back to a branch.

If you want to create a new branch to retain commits you create, you may
do so (now or later) by using -c with the switch command. Example:

  git switch -c <new-branch-name>

Or undo this operation with:

  git switch -

Turn off this advice by setting config variable advice.detachedHead to false

warning: unused workspace dependency `crisp-lsp`
  --> Cargo.toml:43:1
   |
43 | crisp-lsp = { path = "crates/crisp-lsp", version = "1.14.0" }
   | ^^^^^^^^^
   |
   = note: `cargo::unused_workspace_dependencies` is set to `warn` by default
help: consider removing the workspace dependency `crisp-lsp`
warning: unused dependency `tracing`
  --> crates/crpc/Cargo.toml:23:1
   |
23 | tracing.workspace = true
   | ^^^^^^^
   |
   = note: `cargo::unused_dependencies` is set to `warn` by default
help: consider removing the dependency on `tracing`
| Corpus | Metric | v1.14.0 median | HEAD median | Δ |
|---|---|---|---|
  File "<stdin>", line 1
    ow,nw=,
          ^
SyntaxError: invalid syntax
