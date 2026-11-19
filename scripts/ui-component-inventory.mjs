#!/usr/bin/env node
// Development-only AST inventory; no dependency is added to the shipped app.
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import crypto from 'node:crypto';
import assert from 'node:assert/strict';
import { createRequire } from 'node:module';
import { fileURLToPath } from 'node:url';

const require = createRequire(import.meta.url);
const args = process.argv.slice(2);
const option = name => args.includes(name) ? args[args.indexOf(name) + 1] : undefined;
const project = path.resolve(option('--root') ?? path.join(path.dirname(fileURLToPath(import.meta.url)), '..'));
const moduleRoot = option('--module-root');
let ast;
try {
  const load = name => require(require.resolve(name, { paths: [moduleRoot ?? project] }));
  ast = load('@ast-grep/napi');
  const rust = option('--rust-library')
    ? { libraryPath: path.resolve(option('--rust-library')), extensions: ['rs'], languageSymbol: 'tree_sitter_rust', expandoChar: 'µ' }
    : load('@ast-grep/lang-rust');
  ast.registerDynamicLanguage({ rust });
} catch (error) {
  console.error('This developer tool needs @ast-grep/napi and @ast-grep/lang-rust.');
  console.error('Use --module-root <directory containing those installed development packages>, or --rust-library <existing tree-sitter-rust parser library>. No packages are installed automatically.');
  console.error(error.message);
  process.exit(1);
}

// Verify native binding coordinates rather than assuming byte/JS offsets.
const offsetProbe='fn f(){ let 名字 = "中文"; marker(); }';
const probeOffset=ast.parse('rust',offsetProbe).root().findAll({rule:{kind:'call_expression'}})
  .find(node=>node.field('function').text()==='marker').range().start.index;
const positionUnit=probeOffset===offsetProbe.indexOf('marker')?'utf16-code-unit':
  probeOffset===Buffer.byteLength(offsetProbe.slice(0,offsetProbe.indexOf('marker')))?'utf8-byte':null;
assert.ok(positionUnit,'Unsupported AST source coordinate unit');

const constructors = new Set(['new', 'build', 'default', 'from', 'markdown', 'html', 'from_shared', 'from_shared_tool']);
const methods = new Set(['icon', 'tooltip', 'open_dialog', 'open_sheet', 'push_notification', 'dropdown_menu', 'dropdown_menu_with_anchor', 'context_menu', 'overflow_y_scrollbar', 'overflow_x_scrollbar']);
const rootPrimitives = new Set(['div', 'img', 'canvas', 'list', 'uniform_list', 'open_window']);
const layoutFactories = new Set(['h_resizable', 'v_resizable', 'resizable_panel']);
const visualTypes = new Set(['Button','Input','Textarea','Icon','Select','Editor','Spinner','HoverCard','Popover','PopupMenu','List','ListItem','Tab','Tabs','Tree','TextView','SelectableText','ProgressCircle']);
const infrastructureTypes = new Set(['Root','DockArea','DockSkin','ScrollableMask']);
const external = name => ['gpui_kit', 'gpui_component', 'gpui_base'].includes(name);
const recipeFamilies = {
  'controls::button': 'Button', 'controls::content_button': 'BaseButton',
  'controls::action': 'Button', 'controls::quiet_action': 'Button', 'controls::selection_tile': 'Button',
  'controls::icon_action': 'Button', 'controls::compact_outline': 'Button',
  'input::input': 'Input', 'input::textarea': 'Textarea',
  'overlay::tooltip': 'Tooltip', 'overlay::tooltip_element': 'Tooltip',
  'overlay::hover_card': 'HoverCard', 'overlay::popover': 'Popover',
  'menu::popup_menu': 'PopupMenu', 'menu::menu': 'PopupMenu',
  'selector::select': 'Select', 'settings::value_select': 'Select',
  'pane_tabs::pane_header': 'PaneHeader', 'pane_tabs::pane_tabs': 'BaseTabs',
  'pane_tabs::pane_tab': 'BaseTab', 'pane_tabs::pane_tab_icon': 'Icon',
  'pane_tabs::dock_tab': 'BaseTab', 'pane_tabs::dock_tabs': 'BaseTabs',
  'dialog::surface': 'DialogSurface', 'dialog::confirmation': 'Confirmation',
  'dialog::actions': 'DialogActions',
};

function attributes(node) {
  const out = [];
  for (let prev = node.prev(); prev; prev = prev.prev()) {
    if (prev.kind() === 'attribute_item') out.push(prev.text());
    else if (!['line_comment', 'block_comment'].includes(prev.kind())) break;
  }
  return out;
}

// Evaluate only test/test-support predicates. Platform and other feature
// alternatives remain included: these are source sites, not runtime counts.
function cfgValue(expression) {
  const tokens = expression.match(/"(?:\\.|[^"\\])*"|[\w-]+|[(),=]/g) ?? [];
  let i = 0;
  function value() {
    const name = tokens[i++];
    if (tokens[i] === '(') {
      i++;
      const values = [];
      while (i < tokens.length && tokens[i] !== ')') {
        values.push(value());
        if (tokens[i] === ',') i++;
      }
      i++;
      if (name === 'not') return values[0] === null ? null : !values[0];
      if (name === 'all') return values.includes(false) ? false : values.includes(null) ? null : true;
      if (name === 'any') return values.includes(true) ? true : values.includes(null) ? null : false;
      return null;
    }
    if (tokens[i] === '=') {
      i++;
      const setting = tokens[i++];
      return name === 'feature' && ['"test-support"', '"test_support"'].includes(setting) ? false : null;
    }
    return name === 'test' ? false : null;
  }
  return value();
}

function production(node) {
  return !attributes(node).some(attr => {
    if (/^#\[\s*(?:\w+::)*test\s*\]/.test(attr)) return true;
    const cfg = attr.match(/^#\[\s*cfg\s*\(([\s\S]*)\)\s*\]$/);
    return cfg && cfgValue(cfg[1]) === false;
  });
}

function imports(text) {
  const tokens = text.replace(/^.*?\buse\s+/s, '').replace(/\/\/[^\n]*|\/\*[\s\S]*?\*\//g, '')
    .match(/r#\w+|[A-Za-z_]\w*|::|[{},*]/g) ?? [];
  let i = 0;
  const out = [];
  function item(prefix = []) {
    const parts = [];
    while (i < tokens.length && !['{', '}', ',', '*', 'as'].includes(tokens[i])) {
      if (tokens[i] !== '::') parts.push(tokens[i].replace(/^r#/, ''));
      i++;
    }
    const target = [...prefix, ...parts];
    if (tokens[i] === '{') {
      i++;
      while (i < tokens.length && tokens[i] !== '}') {
        item(target);
        if (tokens[i] === ',') i++;
      }
      i++;
    } else if (tokens[i] === '*') {
      i++;
      out.push({ alias: '*', target });
    } else {
      let alias = target.at(-1);
      if (alias === 'self') { target.pop(); alias = target.at(-1); }
      if (tokens[i] === 'as') { i++; alias = tokens[i++]; }
      if (alias && alias !== '_') out.push({ alias, target });
    }
  }
  item();
  return out;
}

function cleanPath(text) {
  let previous;
  do { previous = text; text = text.replace(/<[^<>]*>/g, ''); } while (text !== previous);
  return text.replace(/\s+/g, '').split('::').filter(Boolean);
}

function codeMask(source) {
  const chars = source.split('');
  const blank = (start, end) => { for (let j=start;j<end;j++) if (chars[j] !== '\n' && chars[j] !== '\r') chars[j]=' '; };
  let i=0;
  while (i<source.length) {
    const start=i;
    if (source.startsWith('//',i)) {
      while (i<source.length && source[i] !== '\n') i++;
    } else if (source.startsWith('/*',i)) {
      i+=2; let depth=1;
      while (i<source.length && depth) {
        if (source.startsWith('/*',i)) { depth++; i+=2; }
        else if (source.startsWith('*/',i)) { depth--; i+=2; }
        else i++;
      }
    } else {
      const raw = source.slice(i).match(/^r(#{0,})"/);
      if (raw) {
        const end = source.indexOf('"'+raw[1],i+raw[0].length);
        i=end<0?source.length:end+raw[1].length+1;
      } else if (source[i] === '"') {
        i++;
        while (i<source.length) {
          if (source[i] === '\\') i+=2;
          else if (source[i++] === '"') break;
        }
      } else { i++; continue; }
    }
    blank(start,i);
  }
  return chars.join('');
}

function collect(root) {
  const modules = new Map(), files = new Map(), calls = [], rendered = new Set(), unresolvedModules = [], syntaxNormalizations = [], recoveredSyntax = [];
  const packages = [], targets = [], targetPackages = new Map();
  function visit(file, key, directory) {
    if (modules.has(key)) {
      if (modules.get(key).file !== file) throw new Error(`Competing production module alternatives require review: ${key}: ${modules.get(key).file} and ${file}`);
      return;
    }
    const source = fs.readFileSync(file, 'utf8');
    files.set(path.relative(root, file), source);
    let compatible=source;
    const mask=codeMask(source);
    const replacements=[...mask.matchAll(/\+\s*use\s*<[^>]*>|\basync(?:\s+move)?(?=\s*\|)|&\s*raw\s+(?:const|mut)\b|&\s*raw(?=\s*\[)/g)];
    // Pattern-field attributes cannot contain UI construction. This grammar
    // compatibility pass only touches simple `let Type { ... }` destructuring.
    for (const pattern of mask.matchAll(/\blet\s+[\w:]+\s*\{[^{}]*\}/g)) {
      for (const attribute of pattern[0].matchAll(/#\[\s*cfg\([\s\S]*?\)\]/g)) {
        replacements.push({0:attribute[0],index:pattern.index+attribute.index,kind:'cfg-struct-pattern-attribute'});
      }
    }
    for (const match of replacements.sort((a,b)=>b.index-a.index)) {
      const raw=match[0].startsWith('&');
      const indexedRaw=/^&\s*raw$/.test(match[0]);
      syntaxNormalizations.push({ file:path.relative(root,file), line:source.slice(0,match.index).split('\n').length, kind:match.kind??(indexedRaw?'raw-identifier-reference':raw?'raw-address-reference':match[0].includes('use')?'precise-capture-bound':'async-closure-prefix') });
      const original=source.slice(match.index,match.index+match[0].length);
      const replacement=indexedRaw?original.replace(/\braw\b/,'r_w'):original.replace(/[^\r\n]/gu,(char,index)=>raw&&index===0?'&':' '.repeat(positionUnit==='utf8-byte'?Buffer.byteLength(char):char.length));
      compatible=compatible.slice(0,match.index)+replacement+compatible.slice(match.index+match[0].length);
    }
    const syntax = ast.parse('rust', compatible).root();
    for (const error of syntax.findAll({ rule: { kind:'ERROR' } })) {
      recoveredSyntax.push({ file:path.relative(root, file), line:error.range().start.line+1, text:error.text(), parent:error.parent()?.kind() });
    }
    visitBody(syntax, file, key, directory);
  }
  function visitBody(body, file, key, directory, isInline=false) {
    if (modules.has(key)) throw new Error(`Competing inline module alternatives require review: ${key}`);
    const module = { key, file, bindings: [], definitions: new Map() };
    modules.set(key, module);
    function walk(node) {
      if (!production(node) || node.kind() === 'attribute_item') return;
      const kind = node.kind();
      if (kind === 'mod_item') {
        const name = node.field('name').text();
        module.definitions.set(name,node.range().start.index);
        const next = `${key}::${name}`;
        const inline = node.field('body');
        const override = attributes(node).map(a => a.match(/^#\[path\s*=\s*"([^"]+)"\]$/)?.[1]).find(Boolean);
        const attributeBase=isInline?directory:path.dirname(file);
        if (inline) visitBody(inline, file, next, override?path.resolve(attributeBase,override):path.join(directory, name), true);
        else {
          const candidates = override ? [path.resolve(attributeBase, override)] : [path.join(directory, `${name}.rs`), path.join(directory, name, 'mod.rs')];
          const target = candidates.find(candidate => fs.existsSync(candidate));
          if (target) visit(target, next, path.basename(target) === 'mod.rs' ? path.dirname(target) : path.join(path.dirname(target), path.basename(target, '.rs')));
          else unresolvedModules.push({ file: path.relative(root, file), module: name });
        }
        return;
      }
      if (kind === 'use_declaration') {
        let scope = node.parent();
        while (scope && !['source_file', 'declaration_list', 'block'].includes(scope.kind())) scope = scope.parent();
        const range = scope?.range() ?? body.range();
        for (const binding of imports(node.text())) module.bindings.push({ ...binding, start: range.start.index, end: range.end.index });
      }
      if (['struct_item', 'enum_item', 'function_item', 'type_item'].includes(kind) && node.field('name')) module.definitions.set(node.field('name').text(),node.range().start.index);
      if (kind === 'impl_item' && ['Render', 'RenderOnce', 'Element'].includes(node.field('trait')?.text().split('::').at(-1))) {
        rendered.add(`${key}::${cleanPath(node.field('type').text()).at(-1)}`);
      }
      if (kind === 'impl_item' && !node.field('trait') && node.field('body')?.namedChildren().some(child =>
        child.kind()==='function_item' && child.field('name')?.text()==='render'
        && /Element|Div|AnyView|Select|Button/.test(child.field('return_type')?.text() ?? ''))) {
        rendered.add(`${key}::${cleanPath(node.field('type').text()).at(-1)}`);
      }
      if (kind === 'call_expression' || kind === 'struct_expression') {
        const callee = node.field(kind === 'struct_expression' ? 'name' : 'function');
        if (callee) calls.push({ module, file, node, callee, form: kind });
      }
      for (const child of node.namedChildren()) walk(child);
    }
    for (const child of body.namedChildren()) walk(child);
  }
  for (const group of ['apps', 'ui']) {
    if (!fs.existsSync(path.join(root, group))) continue;
    for (const entry of fs.readdirSync(path.join(root, group), { withFileTypes: true }).sort((a,b) => a.name.localeCompare(b.name))) {
      if (!entry.isDirectory() || (group === 'ui' && !entry.name.startsWith('ui-'))) continue;
      const owner = path.join(root, group, entry.name);
      const manifest = path.join(owner, 'Cargo.toml');
      if (!fs.existsSync(manifest)) continue;
      const name = fs.readFileSync(manifest, 'utf8').match(/\[package\][\s\S]*?\nname\s*=\s*"([^"]+)"/)?.[1];
      if (!name) throw new Error(`Missing package name: ${manifest}`);
      packages.push(name);
      for (const stem of ['lib', 'main']) {
        const file = path.join(owner, 'src', `${stem}.rs`);
        if (fs.existsSync(file)) {
          const key=name.replaceAll('-', '_')+(stem==='main'?'__bin':'');
          targetPackages.set(key,name);
          targets.push({package:name,target:stem,file:path.relative(root,file)});
          visit(file,key,path.dirname(file));
        }
      }
    }
  }
  function absolute(module, parts) {
    if (parts[0] === 'crate') return [module.key.split('::')[0], ...parts.slice(1)];
    if (parts[0] === 'self') return [...module.key.split('::'), ...parts.slice(1)];
    if (parts[0] === 'super') {
      const base = module.key.split('::');
      while (parts[0] === 'super') { base.pop(); parts = parts.slice(1); }
      return [...base, ...parts];
    }
    return parts;
  }
  function resolve(module, parts, position, seen = new Set()) {
    if (!parts.length) return parts;
    const signature = `${module.key}:${parts.join('::')}`;
    if (seen.has(signature)) return parts;
    seen = new Set(seen).add(signature);
    const local = module.bindings.filter(b => b.alias === parts[0] && b.start <= position && b.end >= position)
      .sort((a,b) => (a.end-a.start)-(b.end-b.start))[0];
    if (local) return resolve(module, [...absolute(module, local.target), ...parts.slice(1)], position, seen);
    parts = absolute(module, parts);
    if (external(parts[0])) return parts;
    if (['std','core','alloc','serde','serde_json','anyhow'].includes(parts[0])) return parts;
    for (let i = parts.length - 1; i >= 1; i--) {
      const target = modules.get(parts.slice(0, i).join('::'));
      if (target) {
        const tail = parts.slice(i);
        const binding = target.bindings.find(b => b.alias === tail[0]);
        if (binding) return resolve(target, [...absolute(target, binding.target), ...tail.slice(1)], 0, seen);
        if (target.definitions.has(tail[0])) return parts;
      }
    }
    if (module.definitions.has(parts[0])) return [...module.key.split('::'), ...parts];
    for (const glob of module.bindings.filter(b => b.alias === '*' && b.start <= position && b.end >= position)) {
      const prefix = absolute(module, glob.target);
      if (external(prefix[0])) continue;
      const target = modules.get(prefix.join('::'));
      if (target && (target.definitions.has(parts[0]) || target.bindings.some(b => b.alias === parts[0]))) return resolve(target, parts, 0, seen);
    }
    if (parts[0].startsWith('octarium_')) return parts;
    // Glob-imported public GPUI primitives are recognizable by their actual call.
    const gpuiExports=new Set([...visualTypes,...infrastructureTypes,'Animation','Bounds','Point','Size','ElementId','ElementInputHandler','IndexPath','KeyBinding','Rgba','Hsla','SharedString','TextSelectionRegistration','TextSelectionRun','Transition',...rootPrimitives]);
    if ((gpuiExports.has(parts[0]) || /State$|Handle$/.test(parts[0]))
      && module.bindings.some(b => b.alias === '*' && external(b.target[0]))) return ['gpui_kit', ...parts];
    return [...module.key.split('::'), ...parts];
  }
  const entries = [], methodEntries = [], classificationConflicts = [];
  const used = new Map(), usedMethods = new Set(), candidateOutcomes = new Map();
  let duplicateConstructionVisits=0, duplicateMethodVisits=0;
  for (const call of calls) {
    const location = { file: path.relative(root, call.file), line: call.node.range().start.line + 1, crate: targetPackages.get(call.module.key.split('::')[0]) };
    if (call.callee.kind() === 'field_expression') {
      const method = call.callee.field('field')?.text();
      const field=call.callee.field('field');
      const id=`${location.file}:${field.range().start.index}:${method}`;
      if (methods.has(method) && usedMethods.has(id)) duplicateMethodVisits++;
      if (methods.has(method) && !usedMethods.has(id)) {
        usedMethods.add(id);
        const args=call.node.field('arguments')?.range();
        methodEntries.push({ ...location, line:field.range().start.line+1, column:field.range().start.column+1, offset:field.range().start.index, method, argumentStart:args?.start.index, argumentEnd:args?.end.index });
      }
      continue;
    }
    let parts = cleanPath(call.callee.text());
    if (parts[0] === 'Self') {
      const owner = call.node.ancestors().find(node => node.kind() === 'impl_item');
      if (owner) parts[0] = cleanPath(owner.field('type').text()).at(-1);
    }
    const resolved = resolve(call.module, parts, call.node.range().start.index);
    const name = resolved.join('::');
    const method = resolved.at(-1), type = resolved.at(-2);
    let family, channel, category;
    if (resolved[0] === 'octarium_component' && recipeFamilies[resolved.slice(1).join('::')]) {
      family = recipeFamilies[resolved.slice(1).join('::')]; channel = 'recipe'; category = 'presentation';
    } else if (external(resolved[0]) && rootPrimitives.has(method)) {
      family = method; channel = 'direct'; category = 'primitive';
    } else if (external(resolved[0]) && layoutFactories.has(method)) {
      family = method; channel = 'direct'; category = 'infrastructure';
    } else if (external(resolved[0]) && constructors.has(method) && type) {
      family = type; channel = 'direct';
      category = /State$|Handle$/.test(type) ? 'state' : visualTypes.has(type) ? 'control' : infrastructureTypes.has(type) ? 'infrastructure' : 'support';
    } else if ((constructors.has(method) && rendered.has(resolved.slice(0,-1).join('::'))) || (call.form === 'struct_expression' && rendered.has(name))) {
      family = call.form === 'struct_expression' ? method : type; channel = 'project'; category = 'project-view';
    }
    const offset=call.node.range().start.index;
    const key = `${location.file}:${offset}`;
    const candidate=family || (constructors.has(method) && /^[A-Z]/.test(parts.at(-2)??'')) || call.form==='struct_expression';
    if (candidate) {
      let identity=name;
      if (!external(resolved[0])) {
        const symbol=resolved.slice(0,call.form==='struct_expression'?resolved.length-1:resolved.length-2);
        const definition=modules.get(symbol.join('::'));
        if (definition) {
          const symbolName=call.form==='struct_expression'?method:type;
          identity=`${path.relative(root,definition.file)}#${definition.definitions.get(symbolName)??'unresolved-definition'}::${symbolName}::${method}`;
        }
      }
      const outcome=family?JSON.stringify({family,channel,category,identity}):'unclassified';
      const previousOutcome=candidateOutcomes.get(key);
      if (previousOutcome && previousOutcome!==outcome) classificationConflicts.push({file:location.file,line:location.line,previous:previousOutcome,current:outcome});
      else candidateOutcomes.set(key,outcome);
    }
    if (!family) continue;
    if (resolved.includes('base') && ['Button', 'Tab', 'Tabs'].includes(family)) family = `Base${family}`;
    const previous=used.get(key);
    if (previous) {
      duplicateConstructionVisits++;
      if (previous.family!==family || previous.channel!==channel) classificationConflicts.push({file:location.file,line:location.line,previous:previous.resolved,current:name});
      continue;
    }
    const ownConstructor=call.node.ancestors().find(node=>node.kind()==='impl_item')?.field('type')?.text();
    const ownFunction=call.node.ancestors().find(node=>node.kind()==='function_item')?.field('name')?.text();
    const selfConstruction=channel==='project' && cleanPath(ownConstructor??'').at(-1)===family && constructors.has(ownFunction);
    const siteRole=location.crate==='octarium-component'?'shared-implementation':selfConstruction?'self-construction':'business-use';
    const entry={ ...location, offset, family, channel, category, siteRole, callee:call.callee.text(), resolved:name };
    used.set(key,entry);
    entries.push(entry);
  }
  entries.sort((a,b) => a.family.localeCompare(b.family) || a.file.localeCompare(b.file) || a.line-b.line);
  const groups = new Map();
  for (const entry of entries) {
    const key = `${entry.category}:${entry.family}`;
    if (!groups.has(key)) groups.set(key, { family: entry.family, category: entry.category, directFeature:0, directShared:0, recipeFeature:0, recipeShared:0, projectSites:0, files:new Set(), crates:new Set() });
    const group = groups.get(key), shared = entry.crate === 'octarium-component';
    if (entry.channel === 'project') group.projectSites++;
    else group[`${entry.channel}${shared ? 'Shared' : 'Feature'}`]++;
    group.files.add(entry.file); group.crates.add(entry.crate);
  }
  const summary = [...groups.values()].map(g => ({ ...g, files:g.files.size, crates:g.crates.size }));
  const recipes=Object.entries(recipeFamilies).map(([route,family])=>{
    const uses=entries.filter(e=>e.channel==='recipe' && e.resolved===`octarium_component::${route}`);
    const business=uses.filter(e=>e.siteRole==='business-use');
    const sharedSites=uses.length-business.length;
    return {route,family,adoption:business.length?'business':sharedSites?'shared-internal':'definition-only',businessSites:business.length,sharedSites,files:new Set(business.map(e=>e.file)).size,crates:new Set(business.map(e=>e.crate)).size};
  });
  const businessUsage=[...new Set(entries.filter(e=>['control','presentation','infrastructure','project-view'].includes(e.category)).map(e=>e.family))].sort().map(family=>{
    const sites=entries.filter(e=>e.family===family&&e.siteRole==='business-use');
    return {family,sites:sites.length,files:new Set(sites.map(e=>e.file)).size,crates:new Set(sites.map(e=>e.crate)).size};
  });
  const slotOverlaps=methodEntries.filter(e=>['icon','tooltip'].includes(e.method)).map(slot=>({
    file:slot.file,line:slot.line,slot:slot.method,
    explicitChildren:entries.filter(e=>e.file===slot.file && e.offset>slot.argumentStart && e.offset<slot.argumentEnd && e.family===(slot.method==='icon'?'Icon':'Tooltip')).map(e=>({line:e.line,offset:e.offset})),
  })).filter(e=>e.explicitChildren.length);
  const hash = crypto.createHash('sha256');
  for (const [file,source] of [...files].sort(([a],[b])=>a.localeCompare(b))) hash.update(file).update('\0').update(source).update('\0');
  const deduplication={duplicateConstructionVisits,duplicateMethodVisits,implementationSites:entries.filter(e=>e.siteRole!=='business-use').length,slotOverlapGroups:slotOverlaps.length};
  const collectorHash=crypto.createHash('sha256').update(fs.readFileSync(fileURLToPath(import.meta.url))).digest('hex');
  return { schema:1, positionUnit, collectorHash, sourceHash:hash.digest('hex'), packages, targets, productionFiles:files.size, productionModules:modules.size, unresolvedModules, syntaxNormalizations, recoveredSyntax, classificationConflicts, deduplication, businessUsage, recipes, slotOverlaps, summary, entries, methods:methodEntries };
}

if (args.includes('--self-test')) {
  const temp = fs.mkdtempSync(path.join(os.tmpdir(), 'octarium-inventory-fixture-'));
  try {
    fs.mkdirSync(path.join(temp, 'crates'), { recursive:true });
    fs.mkdirSync(path.join(temp, 'apps/demo/src'), { recursive:true });
    fs.writeFileSync(path.join(temp, 'apps/demo/Cargo.toml'), '[package]\nname = "demo"\n');
    fs.writeFileSync(path.join(temp, 'apps/demo/src/main.rs'), `
use gpui_kit::component::{Icon as Glyph, input::Editor};
use octarium_component::controls::button as command;
#[cfg(any(test, feature = "test-support"))] mod hidden;
#[path="extra/child.rs"] mod first;
#[path="extra/child.rs"] mod second;
mod binary_only;
#[cfg(target_os = "macos")] fn platform() { Glyph::new(name); }
fn main() { command("save").icon(Glyph::new(name)).tooltip(|_,_|octarium_component::overlay::tooltip("hint")); Editor::new(&state); let text = "Icon::new(fake)"; DemoView::new(); }
fn button_roles() { octarium_component::controls::action("import"); octarium_component::controls::quiet_action("replace"); octarium_component::controls::selection_tile("mode", false, &tokens, cx); }
fn precise<类型>() -> impl IntoElement + use<类型> { Editor::new(&state) }
fn closures() { run(async move |cx| { gpui_kit::component::List::new(&state); }); }
fn pattern(value: Sample) { let Sample { #[cfg(test)] count, other } = value; }
fn raw_reference(raw: &[u8]) { let tail = &raw[0..]; }
struct DemoView { value: u8 }
impl Render for DemoView { fn render(&mut self) {} }
impl DemoView { fn new() -> Self { Self { value:0 } } }
#[cfg(test)] mod tests { fn fixture() { Glyph::new(fake); } }
`);
    const originalMain=fs.readFileSync(path.join(temp,'apps/demo/src/main.rs'),'utf8');
    fs.writeFileSync(path.join(temp,'apps/demo/src/lib.rs'),'fn library_only() { gpui_kit::component::Root::new(view, window, cx); }');
    fs.writeFileSync(path.join(temp,'apps/demo/src/binary_only.rs'),'fn binary_only() { gpui_kit::component::ProgressCircle::new(); }');
    fs.mkdirSync(path.join(temp,'apps/demo/src/extra'),{recursive:true});
    fs.writeFileSync(path.join(temp,'apps/demo/src/extra/child.rs'),'fn show() { gpui_kit::component::Spinner::new(); }');
    const result = collect(temp);
    assert.equal(result.entries.filter(e => e.family === 'Icon').length, 2);
    assert.equal(result.entries.filter(e => e.family === 'Editor').length, 2);
    assert.equal(result.entries.filter(e => e.family === 'Button' && e.channel === 'recipe').length, 4);
    for (const name of ['action','quiet_action','selection_tile']) assert.equal(result.recipes.find(row=>row.route===`controls::${name}`).businessSites,1);
    assert.equal(result.entries.filter(e=>e.family==='Spinner').length,1);
    assert.equal(result.entries.filter(e=>e.family==='List').length,1);
    assert.equal(result.businessUsage.find(e=>e.family==='DemoView').sites,1);
    assert.equal(result.deduplication.duplicateConstructionVisits,1);
    assert.equal(result.slotOverlaps.length,2);
    assert.equal(result.productionFiles,4);
    assert.equal(result.targets.length,2);
    assert.equal(result.entries.filter(e=>e.family==='Root').length,1);
    assert.equal(result.entries.filter(e=>e.family==='ProgressCircle').length,1);
    const preciseOffset=originalMain.indexOf('Editor::new(&state)',originalMain.indexOf('fn precise'));
    const expectedOffset=positionUnit==='utf8-byte'?Buffer.byteLength(originalMain.slice(0,preciseOffset)):preciseOffset;
    assert.ok(result.entries.some(e=>e.family==='Editor'&&e.offset===expectedOffset));
    assert.equal(result.recoveredSyntax.length,0,JSON.stringify(result.recoveredSyntax));
    assert.equal(result.classificationConflicts.length,0);
    assert.equal(result.unresolvedModules.length, 0);
    const uiOwner = path.join(temp, 'ui/ui-demo');
    fs.mkdirSync(path.join(uiOwner, 'src'), { recursive:true });
    fs.writeFileSync(path.join(uiOwner, 'Cargo.toml'), '[package]\nname = "octarium-ui-demo"\n');
    fs.writeFileSync(path.join(uiOwner, 'src/lib.rs'), 'fn show() { gpui_kit::component::Icon::new(name); }');
    const withUi = collect(temp);
    assert.equal(withUi.productionFiles, result.productionFiles + 1);
    assert.equal(withUi.targets.length, result.targets.length + 1);
    assert.ok(withUi.entries.some(e => e.family === 'Icon' && e.file === 'ui/ui-demo/src/lib.rs'));
    fs.rmSync(uiOwner, { recursive:true, force:true });
    assert.equal(cfgValue('all(test, target_os = "macos")'), false);
    assert.equal(cfgValue('not(test)'), true);
    for (const name of ['one','two']) fs.writeFileSync(path.join(temp,`apps/demo/src/${name}.rs`),'');
    fs.writeFileSync(path.join(temp,'apps/demo/src/main.rs'),originalMain+'\n#[cfg(target_os="a")] #[path="one.rs"] mod platform;\n#[cfg(target_os="b")] #[path="two.rs"] mod platform;');
    assert.throws(()=>collect(temp),/Competing production module alternatives/);
    fs.writeFileSync(path.join(temp,'apps/demo/src/main.rs'),originalMain+'\nmod first_shadow; mod second_shadow;');
    fs.writeFileSync(path.join(temp,'apps/demo/src/first_shadow.rs'),'use gpui_kit::component::Icon as Widget; #[path="shared_constructor.rs"] mod shared;');
    fs.writeFileSync(path.join(temp,'apps/demo/src/second_shadow.rs'),'struct Widget; #[path="shared_constructor.rs"] mod shared;');
    fs.writeFileSync(path.join(temp,'apps/demo/src/shared_constructor.rs'),'use super::Widget; fn f() { Widget::new(name); }');
    assert.ok(collect(temp).classificationConflicts.some(e=>e.previous==='unclassified'||e.current==='unclassified'));
    fs.writeFileSync(path.join(temp,'apps/demo/src/first_shadow.rs'),'use gpui_kit::component::input::EditorState as Widget; #[path="shared_constructor.rs"] mod shared;');
    fs.writeFileSync(path.join(temp,'apps/demo/src/second_shadow.rs'),'use gpui_kit::base::input::EditorState as Widget; #[path="shared_constructor.rs"] mod shared;');
    assert.ok(collect(temp).classificationConflicts.some(e=>e.previous!=='unclassified'&&e.current!=='unclassified'));
    fs.mkdirSync(path.join(temp,'apps/demo/src/first_local'),{recursive:true});
    fs.mkdirSync(path.join(temp,'apps/demo/src/second_local'),{recursive:true});
    const local=name=>`mod ${name} { struct Widget { value:u8 } impl Render for Widget { fn render(&mut self) {} } impl Widget { fn new(name:()) -> Self { Self { value:0 } } } #[path="../shared_constructor.rs"] mod shared; }`;
    fs.writeFileSync(path.join(temp,'apps/demo/src/main.rs'),originalMain+'\n'+local('first_local')+'\n'+local('second_local'));
    assert.ok(collect(temp).classificationConflicts.some(e=>e.file.endsWith('shared_constructor.rs')));
    console.log('PASS: Rust AST, aliases, cfg exclusion, platform alternatives, compatibility normalization, module reachability, shared-file deduplication, constructor/usage separation and inline-slot overlap detection');
  } finally { fs.rmSync(temp, { recursive:true, force:true }); }
} else {
  const result = collect(project);
  if (result.unresolvedModules.length) {
    console.error(JSON.stringify(result.unresolvedModules));
    process.exitCode = 1;
  }
  if (result.classificationConflicts.length) {
    console.error('Conflicting classifications for the same source site:', JSON.stringify(result.classificationConflicts));
    process.exitCode=1;
  }
  if (result.recoveredSyntax.length && !args.includes('--allow-recovered-syntax')) {
    console.error('AST recovery requires review; rerun with --allow-recovered-syntax only after checking these source locations:');
    console.error(JSON.stringify(result.recoveredSyntax));
    process.exitCode = 1;
  }
  if (option('--check')) {
    const expected=JSON.parse(fs.readFileSync(path.resolve(project,option('--check')),'utf8'));
    if (JSON.stringify(expected)!==JSON.stringify(result)) {
      console.error('Inventory snapshot is stale. Regenerate it after reviewing source and collector changes.');
      process.exitCode=1;
    } else console.log('PASS: inventory snapshot matches current production sources and collector');
  }
  if (option('--json') && !process.exitCode) {
    const output = path.resolve(project, option('--json'));
    fs.mkdirSync(path.dirname(output), { recursive:true });
    fs.writeFileSync(output, JSON.stringify(result, null, 2) + '\n');
  }
  console.log(`${result.productionFiles} production Rust files, ${result.productionModules} modules; source ${result.sourceHash.slice(0,16)}; unresolved=${result.unresolvedModules.length}, recovery=${result.recoveredSyntax.length}, conflicts=${result.classificationConflicts.length}`);
  if (!args.includes('--quiet')) for (const row of result.summary) console.log(`${row.category}\t${row.family}\tfeature=${row.directFeature}+${row.recipeFeature}\tshared=${row.directShared}+${row.recipeShared}\tproject=${row.projectSites}\tfiles=${row.files}\tcrates=${row.crates}`);
}
