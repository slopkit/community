# Release channel

The cram release job (`cram:release` in `.gitlab-ci.yml`) commits the pointers
here: `versions/<version>` and `channels/<channel>`, each one line naming the
release binary in this project's package registry. `build.rs` embeds them and
the hub serves them at `https://community.slopkit.dev/.well-known/cram/`, so a
pointer commit goes live with the deploy it triggers. Do not edit them by hand;
move a channel with the manual `cram:promote` job.
