# Deploying Riftbound's page

How to put AxTable's page for a public site online with Riftbound in it (the build and what
any game's page needs: `table/web/README.md`, "A public site", and `table/web/DEPLOY.md` at the
root of the Arbiter X checkout). The names below are examples: use your own domain and
paths. The public page is <https://ax.bitsycore.com/riftbound/>.

The build, the files it makes, how to serve them and how to update them are in
`table/web/DEPLOY.md` (sections 1, 2 and 5), with `riftbound` for `GAME`. Here: what
Riftbound's page adds, its card images: none, passed through from Riot's host, or hosted as
files (section 3).

## 1. Build

`python3 ax.py table release-web FOLDER`. `riftbound.axpak` holds the card data and the
deck lists; `riftbound-arts.axpak` where each card's image is on Riot's host, the card
backs and the icons (0.1 MB), and **no card image**.

## 2. Serve the files

As `table/web/DEPLOY.md` section 2 says, under `/riftbound/`.

## 3. Card images: three ways

| Way | What the server does | Requests to Riot | Art on your server |
|---|---|---|---|
| None | Nothing. | None. | No. Cards are drawn with no art. |
| Passed through (3a) | A proxy rule under `art/`. | One per image per new visitor (fewer with a cache). | No, or only a cache. |
| Hosted (3b) | Serves the `art/` folder of the release. | None. | Yes: every card image, 52 MB. |

The page is the same in all three: it asks `art/…` beside `index.html` first.

### 3a. Passed through

Riot's image host sends no `Access-Control-Allow-Origin` header, so a page of another site
may not read its images. The page asks its own server first:

```
https://YOUR.DOMAIN/riftbound/art/sanity/images/…?…
        must answer with
https://cmsassets.rgpub.io/sanity/images/…?…      (same path, same query)
```

Without this rule the page works and cards are drawn with no art (it stops asking after
three failures). With it, the images pass through your server: its bandwidth, Riot's images
under your domain. Whoever runs the site decides.

The rule must stay narrow, or it is an open proxy:

- only `GET`, only paths under `/riftbound/art/sanity/images/`, only to
  `cmsassets.rgpub.io`; 404 for anything else under `/riftbound/art/`;
- send `Host: cmsassets.rgpub.io`; do not forward cookies or the referrer; drop `Set-Cookie`
  from the answer;
- do not follow redirects for the client, and limit the request rate per address.

Riot's host answers with `Cache-Control: public, max-age=31536000`: a browser asks for each
image once. A cache in the proxy saves the rest of the traffic.

### 3b. Hosted as files

```bash
python3 ax.py table release-web FOLDER --art
```

adds `FOLDER/art/`: every card image of the art pack in `target/art` (`ax.py rift art`
builds it), as a plain file at the path its address has on Riot's host
(`art/sanity/images/…/HASH-744x1039.png`; 1,101 files, 52 MB; WebP inside, whatever the name
says, which the page does not mind). Serve it with the rest: no proxy rule, and the page
never asks Riot's host. With `--art`, `riftbound-arts.axpak` also holds two pictures as files
(the menus' wall and the table's painting, about 250 KB in all): the page has them when it
opens. The query of each request (`?accountingTag=RB&w=516…`) is ignored by
a file server.

This is hosting Riot's art on your server: the choice of whoever runs it ([TABLE.md](TABLE.md), section 7).
`python3 ax.py rift art --static FOLDER` writes the folder alone.

With hosted files, leave out the `art` blocks of section 4: the page's own block then serves
`art/`. Let these files be cached for long (`Cache-Control: public, max-age=31536000`
on `/riftbound/art/*`): an image never changes under its name.

## 4. Reverse proxy

With Caddy, before the page's own block (`table/web/DEPLOY.md` section 3):

```
handle_path /riftbound/art/* {
	@images {
		method GET
		path /sanity/images/*
	}
	handle @images {
		reverse_proxy https://cmsassets.rgpub.io {
			header_up Host cmsassets.rgpub.io
			header_up -Cookie
			header_up -Referer
			header_down -Set-Cookie
		}
	}
	handle {
		respond 404
	}
}
```

With nginx, beside the page's own block:

```nginx
location /riftbound/art/sanity/images/ {
	limit_except GET { deny all; }
	proxy_pass https://cmsassets.rgpub.io/sanity/images/;
	proxy_ssl_server_name on;
	proxy_set_header Host cmsassets.rgpub.io;
	proxy_set_header Cookie "";
	proxy_set_header Referer "";
	proxy_hide_header Set-Cookie;
}
location /riftbound/art/ { return 404; }
```

Leave the `art` blocks out to deploy without the image rule, or with the images hosted as
files (3b). Both examples were written
for this guide and not run as they are: check them on your server (section 5).

## 5. Check

After the checks of `table/web/DEPLOY.md` section 4:

```bash
curl -sI https://YOUR.DOMAIN/riftbound/riftbound-arts.axpak | grep -i content-length # about 110000 (250000 with --art)
curl -s -o /dev/null -w "%{http_code}\n" https://YOUR.DOMAIN/riftbound/art/x        # 404
```

With the image rule, take an address from the art pack's index (any line with `url:`),
replace `https://cmsassets.rgpub.io/` with `https://YOUR.DOMAIN/riftbound/art/`, and `GET`
it (the host refuses `HEAD`): 200, `image/webp`.

Then open the page:

- Play offers Bot and Online, and no LAN;
- with the image rule, cards show their art after a moment; the card backs and the icons
  show in both cases;
- Online, Host a game: a six-letter code comes from the common server.
