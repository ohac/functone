# Functone 0.1.0

First Linux x86_64 CLI release. This statically linked musl build was tested
on Ubuntu 22.04 x86_64 and NixOS 27.05 x86_64. Verify the archive with the
adjacent SHA-256 file before extracting. Compatibility beyond the tested
environments is not claimed. See the repository README and AI Quickstart for
source installation and authoring guidance.

## Verify the download

```sh
sha256sum -c functone-0.1.0-x86_64-unknown-linux-musl.tar.gz.sha256
tar -xzf functone-0.1.0-x86_64-unknown-linux-musl.tar.gz
cd functone-0.1.0-x86_64-unknown-linux-musl
sha256sum -c SHA256SUMS
./functone --version
```
