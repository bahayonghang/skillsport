// Renders the vendored tauri-bundler 2.11.0 templates without the tauri CLI:
// packaging/windows/nsis/installer.nsi and packaging/windows/wix/main.wxs.
//
// tauri-bundler renders both with the Rust `handlebars` 6 crate: the NSIS
// template with three helpers (`or`, `association-description`,
// `no-escape`) and an NSIS escape function, the WiX template with
// `handlebars::no_escape`. This module implements exactly the Handlebars
// subset the two templates use and throws on anything else, so a template
// upgrade that needs more fails loudly instead of rendering wrong:
//   {{path}}  {{helper arg ...}}  {{#if path}}..{{else}}..{{/if}}
//   {{#unless path}}..{{/unless}}  {{#each path}}..{{/each}}
//   {{#each path as |name|}}  `~` whitespace control
//   paths: name, a.b, this, this.[n], @key, ../ (parent each), block params;
//   `\\{{x}}`
// Standalone block lines are removed like Handlebars does, and maps iterate
// in key order like serde_json. The output was checked byte for byte against
// handlebars-rs 6.4.4 with tauri's helpers (see packaging/windows/README.md).

const NSIS_ESCAPES = {
  '"': '$\\"',
  $: "$$",
  "`": "$\\`",
  "\n": "$\\n",
  "\t": "$\\t",
  "\r": "$\\r",
};

/** tauri-bundler's `register_escape_fn` for NSIS strings. */
export function escapeNsis(value) {
  return [...value].map((char) => NSIS_ESCAPES[char] ?? char).join("");
}

function tokenize(template) {
  const tokens = [];
  const pattern = /\{\{(~?)\s*([\s\S]*?)\s*(~?)\}\}/g;
  let last = 0;
  for (const match of template.matchAll(pattern)) {
    let text = template.slice(last, match.index);
    // Handlebars: `\\{{x}}` is one literal backslash followed by `{{x}}`
    // (the template writes `$INSTDIR\\{{this}}`); `\{{x}}` would be a literal
    // mustache, which the template never uses.
    if (text.endsWith("\\\\")) text = text.slice(0, -1);
    else if (text.endsWith("\\")) throw new Error(`Unsupported escaped mustache: \\${match[0]}`);
    tokens.push({ type: "text", value: text });
    tokens.push({
      type: "tag",
      body: match[2],
      stripBefore: match[1] === "~",
      stripAfter: match[3] === "~",
    });
    last = match.index + match[0].length;
  }
  tokens.push({ type: "text", value: template.slice(last) });
  return tokens;
}

function isBlockTag(body) {
  return body.startsWith("#") || body.startsWith("/") || body === "else";
}

/**
 * Apply `~` and Handlebars' standalone-line rule (a line holding only a block
 * tag disappears, newline included). Standalone is decided on the original
 * text, before any stripping, as Handlebars does.
 */
function normalizeWhitespace(tokens) {
  const standalone = new Set();
  for (let index = 1; index < tokens.length; index += 2) {
    if (!isBlockTag(tokens[index].body)) continue;
    const before = tokens[index - 1].value;
    const after = tokens[index + 1].value;
    const lineStart = before.lastIndexOf("\n");
    const leading = before.slice(lineStart + 1);
    const atLineStart = lineStart >= 0 || index === 1;
    if (atLineStart && /^[ \t]*$/.test(leading) && /^[ \t]*(\r?\n|$)/.test(after)) {
      standalone.add(index);
    }
  }
  for (let index = 1; index < tokens.length; index += 2) {
    const tag = tokens[index];
    const before = tokens[index - 1];
    const after = tokens[index + 1];
    if (tag.stripBefore) before.value = before.value.replace(/\s+$/, "");
    if (tag.stripAfter) after.value = after.value.replace(/^\s+/, "");
    if (standalone.has(index)) {
      before.value = before.value.replace(/[ \t]*$/, "");
      after.value = after.value.replace(/^[ \t]*(\r?\n)?/, "");
    }
  }
  return tokens;
}

function lookup(path, scope) {
  if (path.startsWith("../")) {
    // `../` leaves the innermost `#each` context, like handlebars-rs.
    if (!scope.parent) throw new Error(`No parent context for {{${path}}}`);
    return lookup(path.slice(3), scope.parent);
  }
  if (path === "this") return scope.context;
  if (path === "@key") return scope.key;
  const segments = path.match(/\[[^\]]*\]|[^.[\]]+/g) ?? [];
  const [head, ...rest] = segments;
  let value;
  if (head === "this") {
    value = scope.context;
  } else if (scope.params.has(head)) {
    value = scope.params.get(head);
  } else {
    value = scope.context?.[head];
  }
  for (const segment of rest) {
    if (value === undefined || value === null) return undefined;
    const key = segment.startsWith("[") ? segment.slice(1, -1) : segment;
    value = value[key];
  }
  return value;
}

function toText(value) {
  if (value === undefined || value === null) return "";
  if (typeof value === "string") return value;
  if (typeof value === "number" || typeof value === "boolean") return String(value);
  throw new Error(`Cannot render a ${Array.isArray(value) ? "list" : "map"} as text`);
}

function truthy(value) {
  if (Array.isArray(value)) return value.length > 0;
  if (value && typeof value === "object") return Object.keys(value).length > 0;
  return Boolean(value);
}

const HELPERS = {
  or: (first, second) => (toText(first) === "" ? toText(second) : toText(first)),
  "association-description": (description, ext) =>
    toText(description) === "" ? `${toText(ext).toUpperCase()} File` : toText(description),
};

function renderValue(parts, scope) {
  const [head, ...args] = parts;
  if (head === "no-escape") return toText(lookup(args[0], scope));
  // tauri's helpers write with `out.write`, which handlebars does not escape.
  if (HELPERS[head]) return HELPERS[head](...args.map((arg) => lookup(arg, scope)));
  if (args.length > 0) throw new Error(`Unknown helper: ${head}`);
  return scope.escape(toText(lookup(head, scope)));
}

function renderNodes(nodes, scope) {
  let output = "";
  for (const node of nodes) {
    if (node.type === "text") output += node.value;
    else if (node.type === "value") output += renderValue(node.parts, scope);
    else if (node.type === "if" || node.type === "unless") {
      const matched = truthy(lookup(node.expression, scope)) === (node.type === "if");
      const branch = matched ? node.body : node.inverse;
      output += renderNodes(branch ?? [], scope);
    } else if (node.type === "each") {
      const collection = lookup(node.expression, scope);
      const entries = Array.isArray(collection)
        ? collection.map((value, index) => [index, value])
        : collection && typeof collection === "object"
          ? // serde_json maps iterate in key order (tauri passes BTreeMaps).
            Object.entries(collection).sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0))
          : [];
      if (entries.length === 0) {
        output += renderNodes(node.inverse ?? [], scope);
        continue;
      }
      for (const [key, value] of entries) {
        const params = new Map(scope.params);
        if (node.blockParam) params.set(node.blockParam, value);
        output += renderNodes(node.body, {
          // `#each` moves the context to the item even with a block param.
          context: value,
          key,
          params,
          parent: scope,
          escape: scope.escape,
        });
      }
    }
  }
  return output;
}

function buildTree(template) {
  const tokens = normalizeWhitespace(tokenize(template));
  const root = { type: "root", body: [] };
  const stack = [{ node: root, target: root.body }];
  for (const token of tokens) {
    const frame = stack[stack.length - 1];
    if (token.type === "text") {
      if (token.value) frame.target.push({ type: "text", value: token.value });
      continue;
    }
    const body = token.body;
    if (body.startsWith("#")) {
      const [, name, rest = ""] = body.match(/^#(\S+)\s*(.*)$/) ?? [];
      if (name !== "if" && name !== "unless" && name !== "each") {
        throw new Error(`Unsupported block helper: {{${body}}}`);
      }
      let expression = rest;
      let blockParam;
      const asMatch = rest.match(/^(.*?)\s+as\s+\|(\w+)\|$/);
      if (asMatch) {
        if (name !== "each") throw new Error(`Block params only on #each: {{${body}}}`);
        [, expression, blockParam] = asMatch;
      }
      if (!/^(\.\.\/)*[\w@.[\]]+$/.test(expression)) {
        throw new Error(`Unsupported block expression: {{${body}}}`);
      }
      const node = { type: name, expression, blockParam, body: [], inverse: null };
      frame.target.push(node);
      stack.push({ node, target: node.body });
    } else if (body === "else") {
      if (stack.length === 1) throw new Error("{{else}} outside a block");
      if (frame.node.inverse) throw new Error("Duplicate {{else}}");
      frame.node.inverse = [];
      frame.target = frame.node.inverse;
    } else if (body.startsWith("/")) {
      if (stack.length === 1 || body.slice(1) !== frame.node.type) {
        throw new Error(`Mismatched {{${body}}}`);
      }
      stack.pop();
    } else if (/^[!{>&^]/.test(body)) {
      throw new Error(`Unsupported tag: {{${body}}}`);
    } else {
      frame.target.push({ type: "value", parts: body.split(/\s+/) });
    }
  }
  if (stack.length !== 1) throw new Error(`Unclosed {{#${stack[stack.length - 1].node.type}}}`);
  return root;
}

/** Render `template` with `data` and the given escape function. */
export function renderTemplate(template, data, escape) {
  const root = buildTree(template);
  return renderNodes(root.body, { context: data, key: undefined, params: new Map(), parent: null, escape });
}

/** installer.nsi, rendered the way tauri-bundler 2.11.0 does. */
export function renderNsisTemplate(template, data) {
  return renderTemplate(template, data, escapeNsis);
}

/** main.wxs, rendered the way tauri-bundler 2.11.0 does (`no_escape`). */
export function renderWixTemplate(template, data) {
  return renderTemplate(template, data, (value) => value);
}
