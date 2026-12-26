// SPDX-License-Identifier: EUPL-1.2
//! The pages the status text and cover open. A link is either an address Last.fm gave, checked
//! here, or a page built from an MBID. Nothing is ever built from a track, artist or album name,
//! and the site the music plays on is never linked.
//!
//! ListenBrainz artist and album pages, as linked by MetaBrainz:
//! https://blog.metabrainz.org/2024/02/26/listenbrainz-2023-recap/
//! MusicBrainz URIs: https://musicbrainz.org/doc/MusicBrainz_Identifier
//! Field limits: https://discord.com/developers/docs/social-sdk/classdiscordpp_1_1Activity.html

use serde_json::{Value, json};

/// Discord's limit for `details_url`, `state_url` and `large_url`.
pub const MAX_URL: usize = 256;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Links {
   pub track:  Option<String>,
   pub artist: Option<String>,
   pub album:  Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Page {
   Track,
   Artist,
   Album,
}

/// `url` as an `https` address, if it is a Last.fm page of the wanted kind.
#[must_use]
pub fn lastfm(url: &str, page: Page) -> Option<String> {
   // Last.fm's own sample reply has no scheme.
   let rest = url
      .strip_prefix("https://")
      .or_else(|| url.strip_prefix("http://"))
      .unwrap_or(url);
   let (host, path) = rest.split_once('/')?;
   if !matches!(host, "www.last.fm" | "last.fm")
      || !path.bytes().all(|b| b.is_ascii_graphic() && !b"?#\\\"<>".contains(&b))
   {
      return None;
   }
   let mut parts: Vec<&str> = path.split('/').collect();
   if parts.last() == Some(&"") {
      parts.pop();
   }
   // `/music/…`, or `/<language>/music/…`.
   let mut names = match parts.as_slice() {
      ["music", names @ ..] => names,
      [language, "music", names @ ..]
         if language.len() == 2 && language.bytes().all(|b| b.is_ascii_lowercase()) =>
      {
         names
      },
      _ => return None,
   };
   if names.first() == Some(&"+noredirect") {
      names = &names[1..];
   }
   // `+…` segments are subpages such as `+albums`; dot segments would leave `/music/`.
   let plain = |name: &&str| {
      !name.is_empty()
         && !name.starts_with('+')
         && !matches!(name.to_ascii_lowercase().replace("%2e", ".").as_str(), "." | "..")
   };
   let fits = names.iter().all(plain)
      && match (page, names) {
         (Page::Artist, [_]) => true,
         (Page::Album, [_, album]) => *album != "_",
         (Page::Track, [_, _, _]) => true,
         _ => false,
      };
   let url = format!("https://{rest}");
   (fits && url.len() <= MAX_URL).then_some(url)
}

/// A UUID, the only thing that goes into a built address.
fn mbid(id: &str) -> Option<&str> {
   let ok = id.len() == 36
      && id.bytes().enumerate().all(|(i, b)| {
         if matches!(i, 8 | 13 | 18 | 23) {
            b == b'-'
         } else {
            b.is_ascii_hexdigit()
         }
      });
   ok.then_some(id)
}

#[must_use]
pub fn listenbrainz_artist(id: &str) -> Option<String> {
   mbid(id).map(|id| format!("https://listenbrainz.org/artist/{id}/"))
}

/// ListenBrainz's album pages are release groups, not releases.
#[must_use]
pub fn listenbrainz_album(release_group: &str) -> Option<String> {
   mbid(release_group).map(|id| format!("https://listenbrainz.org/album/{id}/"))
}

/// MusicBrainz, because no ListenBrainz track page is documented.
#[must_use]
pub fn recording(id: &str) -> Option<String> {
   mbid(id).map(|id| format!("https://musicbrainz.org/recording/{id}"))
}

/// Makes the title, artist and cover of `activity` clickable where there is a link for them.
pub fn add(activity: &mut Value, links: &Links) {
   if let Some(url) = &links.track {
      activity["details_url"] = json!(url);
   }
   if let Some(url) = &links.artist {
      activity["state_url"] = json!(url);
   }
   // Without a cover there is nothing to click.
   if let Some(url) = &links.album
      && activity.get("assets").and_then(|a| a.get("large_image")).is_some()
   {
      activity["assets"]["large_url"] = json!(url);
   }
}

#[cfg(test)]
mod tests {
   use super::*;

   const ID: &str = "db92a151-1ac2-438b-bc43-b82e149ddd50";

   #[test]
   fn lastfm_pages_of_each_kind() {
      let artist = "https://www.last.fm/music/The+Meters";
      let track = "https://www.last.fm/music/The+Meters/_/Cissy+Strut";
      let album = "https://www.last.fm/music/John+Summit+&+Hayla/Shiver";
      assert_eq!(lastfm(artist, Page::Artist).as_deref(), Some(artist));
      assert_eq!(lastfm(track, Page::Track).as_deref(), Some(track));
      assert_eq!(lastfm(album, Page::Album).as_deref(), Some(album));
      for (url, page) in [(artist, Page::Track), (track, Page::Album), (album, Page::Artist)] {
         assert_eq!(lastfm(url, page), None, "{url} {page:?}");
      }
      assert!(lastfm("https://www.last.fm/pt/music/Cher", Page::Artist).is_some());
      assert!(lastfm("https://www.last.fm/music/+noredirect/Cher", Page::Artist).is_some());
   }

   #[test]
   fn lastfm_adds_https() {
      for url in ["www.last.fm/music/Cher", "http://www.last.fm/music/Cher"] {
         assert_eq!(lastfm(url, Page::Artist).as_deref(), Some("https://www.last.fm/music/Cher"));
      }
   }

   #[test]
   fn anything_but_a_lastfm_music_page_is_refused() {
      for url in [
         "",
         "Cher",
         "https://youtu.be/1pYg6pWwELg",
         "https://music.youtube.com/music/Cher",
         "https://last.fm.evil.example/music/Cher",
         "https://evil.example/www.last.fm/music/Cher",
         "https://www.last.fm@evil.example/music/Cher",
         "https://www.last.fm:8443/music/Cher",
         "ftp://www.last.fm/music/Cher",
         "javascript:alert(1)//www.last.fm/music/Cher",
         "https://www.last.fm/user/rj",
         "https://www.last.fm/music/",
         "https://www.last.fm/music/..",
         "https://www.last.fm/music/%2e%2E",
         "https://www.last.fm/music/Cher/+albums",
         "https://www.last.fm/music/Cher?next=https://evil.example",
         "https://www.last.fm/music/Cher\\..",
         "https://www.last.fm/music/Cher Live",
         "https://www.last.fm/music/Björk",
      ] {
         for page in [Page::Track, Page::Artist, Page::Album] {
            assert_eq!(lastfm(url, page), None, "{url} {page:?}");
         }
      }
   }

   #[test]
   fn the_length_limit_is_discords() {
      let base = "https://www.last.fm/music/";
      let at = format!("{base}{}", "a".repeat(MAX_URL - base.len()));
      assert!(lastfm(&at, Page::Artist).is_some());
      assert_eq!(lastfm(&format!("{at}a"), Page::Artist), None);
   }

   #[test]
   fn pages_from_mbids_only() {
      assert_eq!(
         listenbrainz_artist(ID).unwrap(),
         "https://listenbrainz.org/artist/db92a151-1ac2-438b-bc43-b82e149ddd50/"
      );
      assert!(listenbrainz_album(ID).unwrap().starts_with("https://listenbrainz.org/album/db92"));
      assert!(recording(ID).unwrap().starts_with("https://musicbrainz.org/recording/db92"));
      for bad in ["", "Rick Astley", "db92a151", "db92a151-1ac2-438b-bc43-b82e149ddd5/", "../../user/x"] {
         assert!(listenbrainz_artist(bad).is_none() && recording(bad).is_none(), "{bad}");
      }
   }

   #[test]
   fn only_the_fields_with_a_link_become_clickable() {
      let links = Links {
         track:  Some("t".into()),
         artist: None,
         album:  Some("al".into()),
      };
      let mut without_cover = json!({"details": "x"});
      add(&mut without_cover, &links);
      assert_eq!(without_cover, json!({"details": "x", "details_url": "t"}));
      let mut with_cover = json!({"assets": {"large_image": "i"}});
      add(&mut with_cover, &links);
      assert_eq!(with_cover["assets"]["large_url"], "al");
      assert!(with_cover.get("state_url").is_none());
   }
}
