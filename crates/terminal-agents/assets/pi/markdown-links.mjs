// Pi owns rendering. Rewrite only destinations in its assistant Markdown.
import { GFM, parser } from "./vendor/lezer-markdown.mjs";

const markdownParser = parser.configure(GFM);
const controls = /[\u0000-\u001f\u007f-\u009f]/u;
const absolute = (path) => typeof path === "string" && path.startsWith("/") && !path.startsWith("//");

function fileHref(raw, cwd) {
  const href = (raw.startsWith("<") && raw.endsWith(">") ? raw.slice(1, -1) : raw)
    .replace(/\\([!-/:-@\x5b-\x60{-~])/g, "$1"); // CommonMark punctuation escapes
  if (!href || href.length > 12288 || controls.test(href) || href.includes("?")) return;

  let path = href;
  const fragment = path.indexOf("#");
  if (fragment !== -1) {
    // A source location is not part of the filename. File opening does not jump.
    if (!/^#L[1-9][0-9]*(?:-L[1-9][0-9]*)?$/.test(path.slice(fragment))) return;
    path = path.slice(0, fragment);
  }
  const isFileUri = path.startsWith("file://");
  if (isFileUri) {
    path = path.slice("file://".length).replace(/^localhost(?=\/)/, "");
    if (!absolute(path)) return;
  } else {
    // Strip :line[:column] only on path-shaped links, never on opaque URI
    // schemes such as tel:123. Other colon-bearing POSIX names can use file://.
    const location = /(?::[1-9][0-9]*){1,2}$/.exec(path);
    if (location && /[/.]/.test(path.slice(0, location.index))) path = path.slice(0, location.index);
    if (/^[a-z][a-z0-9+.-]*:/i.test(path)) return;
  }

  try {
    path = decodeURIComponent(path);
    if (!path || path.startsWith("//") || path.startsWith("~") || controls.test(path)) return;
    if (!absolute(path)) {
      if (!absolute(cwd) || controls.test(cwd)) return;
      // Keep .. segments: normalizing here would change resolution across symlinks.
      path = path.replace(/^(?:\.\/)+/, "").replace(/^\/+/, "") || ".";
      path = cwd.endsWith("/") ? cwd + path : cwd + "/" + path;
    }
    if (Buffer.byteLength(path) > 4096) return;
    const encoded = path.split("/").map((segment) => encodeURIComponent(segment)
      .replace(/[!'()*]/g, (ch) => "%" + ch.charCodeAt(0).toString(16).toUpperCase())).join("/");
    return "file://" + encoded;
  } catch {
    // Malformed percent escapes or invalid Unicode must not enter OSC 8.
    return;
  }
}

export function linkAssistantFiles(markdown, cwd) {
  if (markdown.length > 256 * 1024 || !markdown.includes("](")) return markdown;
  const parts = [];
  let copiedThrough = 0;
  markdownParser.parse(markdown).iterate({
    enter(node) {
      if (node.name === "Image") return false;
      if (node.name !== "URL" || node.node.parent?.name !== "Link") return;
      const raw = markdown.slice(node.from, node.to);
      const href = fileHref(raw, cwd);
      if (!href || href === raw) return;
      parts.push(markdown.slice(copiedThrough, node.from), href);
      copiedThrough = node.to;
    },
  });
  return parts.length ? parts.join("") + markdown.slice(copiedThrough) : markdown;
}
