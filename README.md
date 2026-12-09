# UntrackURL

Remove tracking from links in e-mails. Paste a tracked link and get the real destination back:
UntrackURL unwraps click-tracking redirects (such as `awstrack.me`, SendGrid or Mailchimp) by
decoding them offline, and strips tracking parameters such as `utm_*`.

> Status: early development.

## Run

```sh
cargo run            # http://localhost:8080
docker build -t untrackurl . && docker run -p 8080:8080 untrackurl
```

Endpoints: `/` (web page), `/changelog`, `/healthz` and the API under `/api/v1`
(`/clean`, `/resolve`, `/version`), documented in [`static/openapi.yaml`](static/openapi.yaml).
The API allows cross-origin requests, so browser extensions can use it.

## Configuration

| Variable | Default | Meaning |
| --- | --- | --- |
| `PORT` | `8080` | Listen port |
| `RESOLVE_ENABLED` | `true` | Allow the server-side redirect check |
| `RESOLVE_RATE_PER_MINUTE` | `10` | Redirect checks per client IP per minute |
| `RESOLVE_TIMEOUT_SECS` | `10` | Timeout per request of a redirect check |
| `RESOLVE_MAX_HOPS` | `10` | Maximum redirects followed |
| `TRUST_FORWARDED_FOR` | `false` | Take the client IP from `X-Forwarded-For` (enable behind a reverse proxy) |

## Privacy

Submitted URLs are never logged or stored. Following a redirect server-side is only ever done when
the visitor explicitly asks for it. It then stops as soon as the chain leaves known trackers, so the
destination itself is not contacted, and it only connects to public addresses on ports 80 and 443.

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
