# Running NewsMetric on a server

These steps have not been tried on a real server yet. Nothing has been put online.

## Decide first

- **Permission.** Set `NEWSMETRIC_PUBLIC=1` at least. See [what the terms say](TERMS.md), and get legal advice.
- **Privacy.** The site stores votes with a random id and counts of opened stories. Write a privacy notice for the countries you serve.
- **A contact address** that visitors and Wikipedia may see.

## What it needs

| | |
| --- | --- |
| Memory | 2 GB should do. Not measured on a server |
| Disk | 10 GB: about 450 MB of language models, a database that grows 1.5 MB a day, and about 100 MB for GDELT headlines |
| Traffic | About 120 MB a day for GDELT, if it is on, plus the feeds |
| System | Linux with Python 3.10 or newer, always on. The look back after a week fails if the app was off for long |

## Steps

1. Make a user without special rights, and install the app in its own environment.

```bash
sudo useradd --system --create-home --home-dir /srv/newsmetric newsmetric
```

```bash
sudo -u newsmetric git clone https://github.com/Akshat-afk/NewsMetric.git /srv/newsmetric/app
```

```bash
sudo -u newsmetric python3 -m venv /srv/newsmetric/env
```

```bash
sudo -u newsmetric /srv/newsmetric/env/bin/pip install /srv/newsmetric/app
```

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
Environment=FASTEMBED_CACHE_PATH=/srv/newsmetric/models
Environment=NEWSMETRIC_PUBLIC=1
Environment=NEWSMETRIC_GDELT=1
Environment=NEWSMETRIC_CONTACT=https://your-site.example/contact
ExecStart=/srv/newsmetric/env/bin/newsmetric serve --host 127.0.0.1 --port 8000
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
