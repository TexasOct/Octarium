/* Authored neutral presentation fixtures only. No Pi decoding, filesystem access,
   external resources or production syntax engine. Token colors illustrate the
   native accepted-registry contract; this small tokenizer is NOT that engine. */
export const InformationBodies = (() => {
  "use strict";
  const technical = new Set(["code", "json", "diff", "log"]);
  const keywords = new Set(
    "import from export function const let return if else true false null undefined async await class new pub fn impl use struct enum Self self mut let Ok Err".split(
      " ",
    ),
  );

  // Preserve JSON lexemes (including large numbers, duplicate keys and escapes).
  // JSON.parse validates only; its numeric values are never serialized back.
  function formatJson(source) {
    try {
      JSON.parse(source);
    } catch {
      return null;
    }
    let result = "",
      depth = 0,
      quoted = false,
      escaped = false;
    const indent = () => "  ".repeat(depth);
    const compact = source.trim();
    for (let ix = 0; ix < compact.length; ix++) {
      const ch = compact[ix];
      if (quoted) {
        result += ch;
        if (escaped) escaped = false;
        else if (ch === "\\") escaped = true;
        else if (ch === '"') quoted = false;
        continue;
      }
      if (ch === '"') {
        quoted = true;
        result += ch;
      } else if (/\s/.test(ch)) continue;
      else if (ch === "{" || ch === "[") {
        result += ch;
        depth++;
        if (!/^[\s]*[}\]]/.test(compact.slice(ix + 1)))
          result += `\n${indent()}`;
      } else if (ch === "}" || ch === "]") {
        depth--;
        if (!/[{\[]\s*$/.test(result))
          result = result.trimEnd() + `\n${indent()}`;
        result += ch;
      } else if (ch === ",") result += `,\n${indent()}`;
      else if (ch === ":") result += ": ";
      else result += ch;
    }
    return result;
  }

  function formatKind(format) {
    if (format === "json" || format === "diff") return format;
    if (["typescript", "javascript", "rust", "shell"].includes(format))
      return "code";
    return "text";
  }
  function partFormat(part) {
    return (
      part.language ||
      part.format ||
      (["json", "diff"].includes(part.kind) ? part.kind : "text")
    );
  }
  function create({ el, button, copy, gallery }) {
    function token(parent, text, kind) {
      parent.append(el("span", kind ? `syntax-${kind}` : "", text));
    }
    function highlight(parent, source, language) {
      if (language === "diff") {
        for (const line of source.match(/.*(?:\n|$)/g) || []) {
          if (!line) continue;
          let kind = null;
          if (line.startsWith("@@")) kind = "keyword";
          else if (line.startsWith("+")) kind = "addition";
          else if (line.startsWith("-")) kind = "deletion";
          token(parent, line, kind);
        }
        return;
      }
      if (
        !["json", "typescript", "javascript", "rust", "shell"].includes(
          language,
        )
      ) {
        parent.textContent = source;
        return;
      }
      const pattern =
        /("(?:\\.|[^"\\])*"|'(?:\\.|[^'\\])*'|`(?:\\.|[^`\\])*`|\/\/[^\n]*|#[^\n]*|\b\d+(?:\.\d+)?(?:[eE][+-]?\d+)?\b|\b[A-Za-z_$][\w$]*\b)/g;
      let start = 0;
      for (const match of source.matchAll(pattern)) {
        parent.append(
          document.createTextNode(source.slice(start, match.index)),
        );
        const word = match[0];
        const isString = ['"', "'", "`"].includes(word[0]);
        const key =
          language === "json" &&
          isString &&
          /^\s*:/.test(source.slice(match.index + word.length));
        const comment =
          language !== "json" &&
          (word.startsWith("//") ||
            (language === "shell" && word.startsWith("#")));
        let kind = null;
        if (comment) kind = "comment";
        else if (key) kind = "key";
        else if (isString) kind = "string";
        else if (/^\d/.test(word)) kind = "number";
        else if (keywords.has(word)) kind = "keyword";
        token(parent, word, kind);
        start = match.index + word.length;
      }
      parent.append(document.createTextNode(source.slice(start)));
    }

    function report(container, blocks) {
      for (const block of blocks || []) {
        if (block.kind === "list") {
          const list = el("ul");
          block.items.forEach((text) => list.append(el("li", "", text)));
          container.append(list);
        } else if (block.kind === "code") {
          const pre = el("pre", "result-code");
          highlight(pre, block.text, block.language);
          container.append(pre);
        } else
          container.append(
            el(block.kind === "heading" ? "h4" : "p", "", block.text),
          );
      }
    }

    function payload(title, source, format = "text", options = {}) {
      const kind = options.kind || formatKind(format);
      const section = el("section", `payload result-part part-${kind}`);
      const heading = el("div", "payload-heading");
      const label = el("span", "payload-label", title);
      heading.append(
        label,
        el("span", "payload-format", options.language || format),
      );
      const isTechnical = technical.has(kind);
      let raw = false;
      let wrapped = false;
      const body = el("div", "result-part-content");
      const normalized = kind === "json" ? formatJson(source) : null;
      const hasReadable =
        normalized !== null || Boolean(options.blocks?.length);
      if (hasReadable && options.sourceKind !== "value") {
        const mode = button("原文", null, () => {
          raw = !raw;
          const action = raw ? "查看格式化" : "查看原文";
          mode.textContent = raw ? "格式化" : "原文";
          mode.setAttribute("aria-label", `${action}：${title}`);
          paint();
        });
        mode.className = "result-command";
        mode.removeAttribute("title");
        mode.setAttribute("aria-label", `查看原文：${title}`);
        heading.append(mode);
      }
      if (isTechnical) {
        const wrap = button("自动折行", null, () => {
          wrapped = !wrapped;
          section.classList.toggle("is-wrapped", wrapped);
          wrap.setAttribute("aria-pressed", String(wrapped));
        });
        wrap.className = "result-command";
        wrap.setAttribute("aria-label", `自动折行：${title}`);
        wrap.setAttribute("aria-pressed", "false");
        heading.append(wrap);
      }
      const copyLabel =
        options.sourceKind === "value" ? "复制 JSON 值" : "复制原文";
      const copyButton = button(`${copyLabel}：${title}`, "copy", () =>
        copy(
          source,
          options.sourceKind === "value" ? "已复制 JSON 值" : "已复制原文",
        ),
      );
      copyButton.removeAttribute("title");
      heading.append(copyButton);
      function paint() {
        body.replaceChildren();
        if (!raw && options.blocks?.length) {
          body.className = "result-part-content result-report";
          report(body, options.blocks);
        } else {
          body.className = "result-part-content";
          const pre = el(
            isTechnical || raw ? "pre" : "div",
            isTechnical || raw ? "result-code" : "payload-text",
          );
          const displayed = !raw && normalized !== null ? normalized : source;
          let language = null;
          if (!raw) {
            if (kind === "json" && normalized !== null) language = "json";
            else if (kind === "diff") language = "diff";
            else if (kind === "code") language = options.language || format;
          }
          highlight(pre, displayed, language);
          body.append(pre);
        }
      }
      section.append(heading, body);
      if (kind === "json" && normalized === null)
        section.append(
          el(
            "p",
            "result-caption",
            "JSON 尚不完整，保留已收到的原文；未推断缺失字段。",
          ),
        );
      paint();
      return section;
    }

    function sourceDetails(source) {
      const details = el("details", "result-source");
      details.append(el("summary", "", "来源数据 · JSON 值"));
      details.append(
        el(
          "p",
          "result-caption",
          "用于检查字段和值，不代表原始 JSONL 字节。示例未触发协议解析。",
        ),
      );
      details.append(
        payload("来源 JSON 值", JSON.stringify(source, null, 2), "json", {
          sourceKind: "value",
        }),
      );
      return details;
    }

    function artifact(part) {
      const node = el("section", "result-artifact");
      node.append(
        el("div", "result-artifact-title", part.title),
        el("p", "result-caption", part.description),
      );
      const open = button(part.action || "打开报告…", null, () => {
        const dialog = document.createElement("dialog");
        dialog.className = "result-dialog";
        dialog.setAttribute("aria-label", part.title);
        const header = el("header", "result-dialog-header");
        header.append(el("strong", "", part.title));
        const close = button("关闭", null, () => dialog.close());
        header.append(close);
        const content = el("div", "result-dialog-content");
        content.append(
          el(
            "p",
            "result-caption",
            "本地构造内容，仅在主动打开后挂载；不读取路径、不联网。",
          ),
        );
        if (part.available === false)
          content.append(el("p", "", "文件不可用。保留引用，未取得内容。"));
        else
          content.append(
            payload(part.title, part.content || "", part.format || "text", {
              ...part,
              kind: part.contentKind || "text",
            }),
          );
        dialog.append(header, content);
        document.body.append(dialog);
        dialog.addEventListener(
          "close",
          () => {
            dialog.remove();
            open.focus();
          },
          { once: true },
        );
        dialog.showModal();
        close.focus();
      });
      open.className = "result-command artifact-open";
      node.append(open);
      return node;
    }

    function resultBody(result) {
      const frame = el("div", "result-frame");
      frame.dataset.resultId = result.id;
      if (result.evidence)
        frame.append(el("p", "result-evidence", result.evidence));
      const viewport = el("div", "result-viewport");
      viewport.tabIndex = 0;
      viewport.setAttribute("role", "region");
      viewport.setAttribute("aria-label", result.label || "工具结果");
      for (const part of result.parts) {
        const unit = el("div", "result-unit");
        unit.dataset.partId = part.id;
        if (part.kind === "image") {
          unit.append(
            el("p", "result-caption", part.title),
            gallery(part.images),
          );
        } else if (part.kind === "artifact") unit.append(artifact(part));
        else if (part.kind === "diagnostics") {
          const list = el("ul", "result-findings");
          for (const finding of part.findings) {
            const row = el("li");
            row.append(
              el(
                "span",
                `finding-severity severity-${finding.severity}`,
                finding.severity === "error" ? "错误" : "警告",
              ),
              el("span", "finding-location", finding.location),
              el("p", "", finding.message),
            );
            list.append(row);
          }
          const original = el("details", "result-source");
          original.append(
            el("summary", "", "诊断原文"),
            payload("诊断原文", part.source),
          );
          unit.append(list, original);
        } else if (part.kind === "reference") {
          const title = el("div", "result-artifact-title", part.title);
          unit.append(title);
          const link = el("a", "result-external", part.url);
          link.href = part.url;
          link.target = "_blank";
          link.rel = "noopener noreferrer";
          unit.append(link, el("p", "result-caption", part.description));
        } else if (part.kind === "receipt") {
          unit.append(el("p", "result-receipt", part.source));
          if (part.target) {
            const locate = button("定位结果", null, () => {
              const target = [
                ...document.querySelectorAll("[data-stream-id]"),
              ].find((node) => node.dataset.streamId === part.target);
              if (!target) return;
              if (target.tagName === "DETAILS") target.open = true;
              for (
                let parent = target.parentElement;
                parent;
                parent = parent.parentElement
              )
                if (parent.tagName === "DETAILS") parent.open = true;
              target.scrollIntoView({ block: "nearest" });
              (target.querySelector("summary") || target).focus();
            });
            locate.className = "result-command";
            unit.append(locate);
          }
        } else
          unit.append(payload(part.title, part.source, partFormat(part), part));
        viewport.append(unit);
      }
      frame.append(viewport);
      if (result.input) {
        const input = el("details", "result-input");
        input.append(el("summary", "", "完整输入"));
        input.append(
          payload("输入", result.input.source, result.input.format || "json"),
        );
        frame.append(input);
      }
      if (result.sourceValue) frame.append(sourceDetails(result.sourceValue));
      return frame;
    }
    return { payload, resultBody };
  }
  return Object.freeze({ create, formatJson });
})();
