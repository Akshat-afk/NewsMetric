# Running NewsMetric on a server

These steps have not been tried on a real server yet, and the program has only run on a Mac so far. Nothing has been put online.

## Decide first

- **Permission.** Set `NEWSMETRIC_PUBLIC=1` at least. See [what the terms say](TERMS.md), and get legal advice.
- **Privacy.** The site stores votes with a random id and counts of opened stories. Write a privacy notice for the countries you serve.
- **A contact address** that visitors and Wikipedia may see.

## What it needs

| | |
| --- | --- |
| Memory | 4 GB. On a Mac, a refresh that translated 650 headlines at once used 3 GB, and one with English only 0.7 GB |
| Disk | 10 GB: about 450 MB of language models, a database that grows 1.5 MB a day, and about 100 MB for GDELT headlines |
| Traffic | About 120 MB a day for GDELT, if it is on, plus the feeds |
| System | A recent 64-bit Linux, always on. Rust 1.92 or newer and a C compiler to build the program. The look back after a week fails if the app was off for long |

## Steps

1. Make a user without special rights, and build the program. `rustup` from [rustup.rs](https://rustup.rs) installs Rust for the user who runs it.

```bash
sudo useradd --system --create-home --home-dir /srv/newsmetric newsmetric
```

```bash
git clone https://github.com/Akshat-afk/NewsMetric.git && cd NewsMetric
```

```bash
cargo build --release --manifest-path engine/Cargo.toml
```

```bash
sudo install engine/target/release/newsmetric /usr/local/bin/newsmetric
```

The pages are inside the program, so this one file is all the server needs.

2. Save this as `/etc/systemd/system/newsmetric.service`. Run only one of these per database.

```ini
[Unit]
Description=NewsMetric
After=network-online.target
Wants=network-online.target

[Service]
User=newsmetric
WorkingDirectory=/srv/newsmetric
Environment=NEWSMETRIC_DB=/srv/newsmetric/newsmetric.db
Environment=NEWSMETRIC_MODELS=/srv/newsmetric/models
Environment=NEWSMETRIC_PUBLIC=1
Environment=NEWSMETRIC_GDELT=1
Environment=NEWSMETRIC_CONTACT=https://your-site.example/contact
ExecStart=/usr/local/bin/newsmetric serve --host 127.0.0.1 --port 8000
Restart=always
RestartSec=10
NoNewPrivileges=true
ProtectSystem=strict
ReadWritePaths=/srv/newsmetric
PrivateTmp=true

[Install]
WantedBy=multi-user.target
```

```bash
sudo systemctl enable --now newsmetric
```

3. Put a web server with HTTPS in front. With Caddy on the same machine, `/etc/caddy/Caddyfile` needs only this, and it gets the certificate itself:

```
your-site.example {
    encode gzip
    reverse_proxy 127.0.0.1:8000
}
```

4. Open only ports 80 and 443 to the outside, and 22 for yourself.

5. Copy the database every day, and keep the copies on another machine. This is safe while the app runs:

```bash
sqlite3 /srv/newsmetric/newsmetric.db ".backup '/srv/newsmetric/backup.db'"
```

## Look after it

- `journalctl -u newsmetric` shows each refresh, and which feeds failed.
- The page says so itself when the news is more than three hours old.
- `newsmetric history` shows if a new version of the ranking went live, and `newsmetric restore 1` goes back.
