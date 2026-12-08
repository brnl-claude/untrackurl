# UntrackURL

Remove tracking from links in e-mails. Paste a tracked link and get the real destination back:
UntrackURL unwraps click-tracking redirects (such as `awstrack.me`, SendGrid or Mailchimp) by
decoding them offline, and strips tracking parameters such as `utm_*`.

> Status: early development. The decoder engine works; the web page and API are being built.

## Run

```sh
cargo run            # http://localhost:8080
docker build -t untrackurl . && docker run -p 8080:8080 untrackurl
```

Endpoints: `/` (web page), `/healthz`, `/api/v1/version`.

## Privacy

Submitted URLs are never logged or stored. Following a redirect server-side is only ever done when
the visitor explicitly asks for it.

## Releases

Versions follow [SemVer](https://semver.org) and are cut automatically by
[release-please](https://github.com/googleapis/release-please) from
[Conventional Commits](https://www.conventionalcommits.org). Container images are published to
`harbor.my.cloud64.net`. See [CHANGELOG.md](CHANGELOG.md).

## Contributing

New tracker patterns are very welcome. See [CONTRIBUTING.md](CONTRIBUTING.md).

## License

The ClearURLs rule data in `rules/clearurls/` is from [ClearURLs/Rules](https://github.com/ClearURLs/Rules)
and is licensed under the [LGPL-3.0](rules/clearurls/LICENSE).

Everything else is licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT license](LICENSE-MIT)
at your option.
