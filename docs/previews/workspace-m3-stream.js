/* Standalone visual fixtures for the native Stream body inventory.
   This preview has no Pi connection and does not write workspace state.
   Plain source strings are retained for selection and Copy. */
(() => {
  'use strict';

  const root = document.documentElement;
  const frame = document.querySelector('.window');
  const viewport = document.querySelector('#stream-viewport');
  const stream = document.querySelector('#stream-content');
  const scenePicker = document.querySelector('#stream-scene');
  const disclosureToggle = document.querySelector('#disclosure-toggle');
  const jumpButton = document.querySelector('#jump-latest');
  const input = document.querySelector('textarea');
  const sendButton = document.querySelector('.composer-actions .send');
  const composer = document.querySelector('.composer');
  const attachmentTray = document.querySelector('#composer-attachments');
  const imagePicker = document.querySelector('#image-picker');
  const attachButton = document.querySelector('#attach-image');
  const attachmentFeedback = document.querySelector('#attachment-feedback');
  const imageDialog = document.querySelector('#image-dialog');
  const systemTheme = matchMedia('(prefers-color-scheme: dark)');
  const params = new URLSearchParams(location.search);
  let appearanceMode = 'system';
  let preset = 'Rose';
  let generationTimer;
  let draftImages = [];
  let nextImageId = 0;
  let dragDepth = 0;
  const objectUrls = new Set();
  const IMAGE_LAYOUTS = [
    { key: 'gallery', label: 'A · 气泡内拼图' },
    { key: 'detached', label: 'B · 图片与文字分开' },
    { key: 'compact', label: 'C · 紧凑附件列表' },
  ];
  const SAMPLE_IMAGES = [
    { name: '标签筛选方案.png', src: 'stream-m3-assets/workspace-reference.png', mime: 'image/png', width: 960, height: 640 },
    { name: '空结果方案.png', src: 'stream-m3-assets/composer-light-reference.png', mime: 'image/png', width: 960, height: 640 },
  ];

  const STATES = {
    queued: { label: '排队中', icon: 'clock' },
    running: { label: '执行中', icon: null },
    waiting: { label: '等待输入', icon: 'clock' },
    succeeded: { label: '完成', icon: 'check' },
    failed: { label: '失败', icon: 'error' },
    cancelled: { label: '已取消', icon: 'cancelled' },
    interrupted: { label: '已中断', icon: 'warning' },
  };
  const SEEDS = window.PreviewAppearance.presets;
  const THOUGHT = '先确认根目录和 src 的组织方式，再读取项目说明。\n\n如果预期文件不存在，就从已有文件重新确认入口。\n\t保留原始输出，不根据文件名猜测模块职责。';
  const README = '# Moss Notes\n\n一个用于演示的本地笔记项目。搜索与标签模块位于 src。\n\n```sh\nnpm run verify\n```\n';
  const terminal = (summary, state, output, extra = {}) => ({
    kind: 'terminal', title: 'bash', summary, state,
    sections: [
      { label: '输入', format: 'terminal', source: summary },
      { label: '输出', format: 'terminal', source: output, error: state === 'failed' },
    ], ...extra,
  });
  const readFile = (path, source, extra = {}) => ({
    kind: 'tool', title: 'read', icon: 'file', summary: path, state: 'succeeded',
    sections: [
      { label: '输入', format: 'json', source: JSON.stringify({ path }, null, 2) },
      { label: '输出', format: 'code', source },
    ], ...extra,
  });
  const thinking = (source = THOUGHT) => ({
    kind: 'thinking', title: '思考', icon: 'thinking',
    sections: [{ format: 'thinking', source }],
  });
  const modelMarker = { kind: 'marker', icon: 'bot', title: '模型已切换', value: 'demo / code-model' };
  const levelMarker = { kind: 'marker', icon: 'info', title: '思考等级已调整', value: 'Low' };

  // Expanded samples represent a previously opened disclosure; new rows start collapsed.
  const SCENES = {
    workspace: {
      title: '为笔记添加标签筛选',
      items: [
        { kind: 'user', source: '为 Moss Notes 加上标签筛选。保留搜索输入，支持用键盘切换标签。' },
        { kind: 'assistant', source: '我会先确认搜索与标签模块的边界，再补充筛选状态和键盘操作。交互检查会在旁边的会话中跟进。' },
        thinking('搜索词和选中标签独立保存，切换标签不清空输入。结果为空时保留恢复入口。'),
        readFile('src/search.ts', 'export function searchNotes(notes, query, tag) {\n  return notes.filter(note =>\n    matchesText(note, query) && matchesTag(note, tag)\n  );\n}\n'),
        readFile('src/tags.ts', 'export const tags = ["全部", "灵感", "工作", "阅读"];\n'),
        { kind: 'subagents' },
        { kind: 'assistant', source: '### 筛选流程已整理\n\n- 搜索词与标签可以组合筛选。\n- 切换标签时保留已有输入。\n- 键盘操作与空结果提示交给子代理检查。\n\n相关文件：src/search.ts、src/tags.ts。', blocks: [
          { type: 'h3', text: '筛选流程已整理' },
          { type: 'list', items: ['搜索词与标签可以组合筛选。', '切换标签时保留已有输入。', '键盘操作与空结果提示交给子代理检查。'] },
          { type: 'p', parts: ['可以打开 ', { file: 'src/search.ts' }, ' 查看筛选逻辑，再到右侧检查会话看交互结果。'] },
        ] },
      ],
    },
    overview: {
      title: '认识这个项目',
      items: [
        { kind: 'user', source: '帮我梳理项目结构，找到开发入口。' },
        { kind: 'assistant', source: '我会先查看项目说明和目录，再整理模块之间的关系。' },
        thinking('先读取项目说明，再根据实际文件确认入口，避免只凭目录名推测。'),
        readFile('README.md', README),
        terminal('rg --files src', 'succeeded', 'src/app.ts\nsrc/search.ts\nsrc/tags.ts\n'),
        { kind: 'assistant', source: '### 从这里开始\n\n`src/app.ts` 是程序入口。搜索和标签筛选由独立模块组织，可以先阅读 README，再从入口追踪调用。', blocks: [
          { type: 'h3', text: '从这里开始' },
          { type: 'p', parts: [{ code: 'src/app.ts' }, ' 是程序入口。搜索与标签筛选由独立模块组织，可以先阅读 ', { file: 'README.md' }, '，再从入口追踪调用。'] },
        ] },
      ],
    },
    entries: { title: 'Pi entry 样式审阅', items: [{ kind: 'entries', inventory: 'entries' }] },
    custom: { title: 'Custom 状态家族', items: [{ kind: 'entries', inventory: 'custom' }] },
    subagents: {
      title: '子代理执行与结果',
      items: [
        { kind: 'user', source: '请检查 Moss Notes 标签筛选的实现、键盘操作和空结果提示。' },
        { kind: 'assistant', source: '已委派索引检查与交互评审。可以查看代理状态，展开执行层级，或点开任务与结果。' },
        { kind: 'subagents' },
      ],
    },
    images: {
      title: '参考图片调整筛选栏',
      items: [
        { kind: 'user', source: '参考这两张设计图，为 Moss Notes 调整标签筛选栏和空结果提示。\n保留搜索内容，提供清除筛选的入口。', images: SAMPLE_IMAGES },
        { kind: 'assistant', source: '筛选栏可以放在搜索输入框下方。无匹配结果时保留搜索词，并给出清除筛选的操作。' },
        { kind: 'user', source: '', images: [SAMPLE_IMAGES[0]] },
        { kind: 'assistant', source: '收到标签筛选的补充参考。会继续沿用相同的间距与选中样式。' },
      ],
    },
    conversation: {
      title: '分析下项目结构',
      items: [
        modelMarker, levelMarker,
        { kind: 'user', source: '分析下项目结构' },
        { kind: 'assistant', source: '我先查看目录和项目说明，再确认各模块的入口。' },
        thinking(),
        terminal('ls -la', 'succeeded', 'package.json\nREADME.md\nsrc/\ntests/\n'),
        readFile('README.md', README),
        terminal('cat src/archive.ts', 'failed', 'cat: src/archive.ts: No such file or directory\n', {
          open: true, hint: '预期文件不存在。后续调用将从已有目录确认项目入口。',
        }),
        thinking('src/archive.ts 不存在，先检查 src 下的实际目录，再选择要读取的文件。'),
        terminal('rg --files src', 'succeeded', 'src/app.ts\nsrc/search.ts\nsrc/tags.ts\n'),
        { kind: 'assistant', blocks: [
          { type: 'p', parts: ['已找到项目说明和源代码目录。可以从 ', { file: 'README.md' }, ' 开始，再按模块查看入口文件。'] },
          { type: 'p', parts: ['一次调用因文件不存在而失败，目录检查已继续完成。'] },
        ], source: '已找到项目说明和源代码目录。可以从 README.md 开始，再按模块查看入口文件。\n\n一次调用因文件不存在而失败，目录检查已继续完成。' },
      ],
    },
    types: {
      title: 'Stream 信息类型',
      items: [
        modelMarker, levelMarker,
        { kind: 'user', source: '整理项目结构，并保留代码、工具输出和附件。\n路径较长时允许换行，完整内容仍然可以选择和复制。' },
        { kind: 'image', title: '图片', icon: 'image' },
        { kind: 'assistant', source: '### 项目入口\n\n从 README.md 开始查看说明。`src` 保存搜索与标签模块。\n\n- 项目说明：README.md\n- 开发命令：package.json\n\n> 以下代码来自虚构的笔记项目。\n\n```ts\nexport function clearFilters() {\n  selectedTag = "全部";\n}\n```\n', blocks: [
          { type: 'h3', text: '项目入口' },
          { type: 'p', parts: ['从 ', { file: 'README.md' }, ' 开始查看说明。', { code: 'src' }, ' 保存搜索与标签模块。'] },
          { type: 'list', items: ['项目说明：README.md', '开发命令：package.json'] },
          { type: 'quote', text: '以下代码来自虚构的笔记项目。' },
          { type: 'payload', label: '代码', format: 'code', source: 'export function clearFilters() {\n  selectedTag = "全部";\n}\n' },
        ] },
        thinking('## 这里是原始思考文本\n\n```text\n这些 Markdown 符号按原文保留。\n```\n\t包括缩进和空行。'),
        readFile('README.md', README),
        terminal('npm run verify', 'succeeded', 'PASS tests/search.test.ts\nPASS tests/keyboard.test.ts\n'),
        { kind: 'tool', title: 'search', icon: 'tool', summary: '项目入口', state: 'running', sections: [
          { label: '输入', format: 'incomplete-json', source: '{\n  "query": "项目入口",\n  "paths": [' },
          { label: '输出', format: 'text', source: '正在接收工具参数，尚无结果。' },
        ] },
        { kind: 'notice', title: '扩展通知', icon: 'info', severity: 'info', source: '会话配置已加载。' },
        { kind: 'notice', title: '扩展警告', icon: 'warning', severity: 'warning', source: '部分扩展未启用，当前会话可以继续。' },
        { kind: 'notice', title: '扩展错误', icon: 'error', severity: 'error', source: '扩展请求被拒绝：401 Unauthorized。' },
        { kind: 'diagnostic', title: '诊断', icon: 'warning', severity: 'warning', source: 'No project session found; creating a new session.' },
        { kind: 'marker', title: '后台任务', icon: 'clock', value: '索引项目文件', state: 'running' },
        { kind: 'marker', title: '子代理', icon: 'agents', value: '检查开发入口', state: 'succeeded', source: '已找到 package.json，并完成开发命令检查。' },
        { kind: 'message', title: '系统消息', icon: 'info', source: '会话恢复完成。' },
        { kind: 'message', title: '分支摘要', icon: 'branch', source: '本分支保留项目结构分析，尚未修改源文件。' },
        { kind: 'message', title: '上下文摘要', icon: 'archive', source: '已保留项目路径、已读取文件和待处理问题。' },
        { kind: 'message', title: '扩展消息', icon: 'info', source: '自定义消息使用同一正文排版。' },
        { kind: 'notice', title: '扩展通知', icon: 'info', severity: 'unknown', source: '未知通知等级保留原文，不推断成功或失败。' },
        { kind: 'raw', title: '未知内容', icon: 'raw', source: '{\n  "type": "custom_event",\n  "payload": {\n    "message": "保留完整的原始内容",\n    "items": ["README.md", "package.json"]\n  }\n}' },
        { kind: 'placeholder' },
      ],
    },
    states: {
      title: '工具执行状态',
      items: [
        { kind: 'user', source: '展示工具在不同执行状态下的样式。' },
        { kind: 'assistant', source: '工具状态以图标显示，悬停可查看具体状态。展开任意调用，可以查看输入和输出。' },
        terminal('npm run verify', 'queued', '任务排队中，尚无输出。'),
        terminal('rg --files src', 'running', 'src/app.ts\nsrc/search.ts\n'),
        { kind: 'tool', title: 'write', icon: 'file', summary: 'README.md', state: 'waiting', sections: [
          { label: '输入', format: 'json', source: '{\n  "path": "README.md",\n  "content": "# Development"\n}' },
          { label: '输出', format: 'text', source: '等待输入后继续。' },
        ] },
        readFile('README.md', README),
        terminal('cat src/archive.ts', 'failed', 'cat: src/archive.ts: No such file or directory\n', { open: true }),
        terminal('npm run verify', 'cancelled', '执行前已取消，未启动命令。'),
        terminal('npm run verify', 'interrupted', '连接中断，执行结果尚未确认。'),
        { kind: 'marker', title: '后台任务', icon: 'clock', value: '生成文件索引', state: 'queued' },
        { kind: 'marker', title: '子代理', icon: 'agents', value: '检查模块依赖', state: 'running' },
        thinking(),
        { kind: 'placeholder' },
      ],
    },
    notices: {
      title: '通知与诊断',
      items: [
        { kind: 'notice', title: '会话已恢复', icon: 'info', severity: 'info', source: '已加载保存的消息，可以继续输入。' },
        modelMarker, levelMarker,
        { kind: 'user', source: '继续检查项目，遇到错误时保留原始原因。' },
        { kind: 'notice', title: '部分能力不可用', icon: 'warning', severity: 'warning', source: '模型发现请求失败，当前会话将使用已选模型。' },
        { kind: 'diagnostic', title: '模型列表暂不可用', icon: 'error', severity: 'error', source: '示例服务返回 401 Unauthorized，当前会话保留已选模型。' },
        { kind: 'notice', title: '连接中断', icon: 'error', severity: 'error', source: 'Pi 连接已断开。本地消息仍然保留。', action: 'retry' },
        terminal('cat src/archive.ts', 'failed', 'cat: src/archive.ts: No such file or directory\n', { open: true }),
        { kind: 'assistant', source: '这个路径下没有 archive.ts。可以从已有文件继续检查，失败输出会保留在对应调用中。' },
        { kind: 'raw', title: '未知事件', icon: 'raw', source: '{\n  "type": "extension_event",\n  "detail": "无法确认结构的内容按原文展示"\n}' },
      ],
    },
  };

  SCENES.tools = {
    title: '工具调用样式',
    items: [
      ...SCENES.conversation.items.slice(4),
      { kind: 'tool', title: 'write', icon: 'file', summary: 'docs/project-structure.md', state: 'succeeded', sections: [
        { label: '输入', format: 'json', source: '{\n  "path": "docs/project-structure.md",\n  "content": "# 项目结构\\n\\n搜索与标签模块位于 src。\\n"\n}' },
        { label: '输出', format: 'text', source: '已写入 docs/project-structure.md。\n' },
      ] },
      { kind: 'tool', title: 'edit', icon: 'code', summary: 'README.md', state: 'succeeded', sections: [
        { label: '输入', format: 'json', source: '{\n  "path": "README.md",\n  "oldText": "搜索与标签模块位于 src。",\n  "newText": "搜索与标签模块位于 src，开发命令见 package.json。"\n}' },
        { label: '输出', format: 'code', source: '- 搜索与标签模块位于 src。\n+ 搜索与标签模块位于 src，开发命令见 package.json。\n' },
      ] },
      { kind: 'tool', title: 'search', icon: 'tool', summary: '查找搜索与标签筛选入口', state: 'running', sections: [
        { label: '输入', format: 'incomplete-json', source: '{\n  "query": "searchNotes matchesTag",\n  "paths": [' },
        { label: '输出', format: 'text', source: '尚未收到结果。' },
      ] },
      terminal('rg --line-number --glob "*.ts" "searchNotes|matchesTag|clearFilters" src/search.ts src/tags.ts src/components/filter-bar.ts', 'succeeded', 'src/search.ts:3:export function searchNotes(notes, query, tag) {\n\tsrc/tags.ts:3:export function matchesTag(note, tag) {\n'),
    ],
  };

  function el(tag, className, text) {
    const node = document.createElement(tag);
    if (className) node.className = className;
    if (text !== undefined) node.textContent = text;
    return node;
  }

  function icon(name, className) {
    const svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
    svg.setAttribute('aria-hidden', 'true');
    if (className) svg.setAttribute('class', className);
    const use = document.createElementNS('http://www.w3.org/2000/svg', 'use');
    use.setAttribute('href', `#${name}`);
    svg.append(use);
    return svg;
  }

  function announce(text) {
    document.querySelector('#stream-feedback').textContent = text;
  }

  function imageMeta(image) {
    const dimensions = image.width && image.height ? `${image.width} × ${image.height}` : '';
    const size = image.size ? (image.size < 1024 * 1024 ? `${Math.ceil(image.size / 1024)} KB` : `${(image.size / (1024 * 1024)).toFixed(1)} MB`) : '';
    return [dimensions, size, image.mime].filter(Boolean).join(' · ');
  }

  function openImage(image) {
    const fullImage = imageDialog.querySelector('img');
    fullImage.src = image.src;
    fullImage.alt = image.name;
    document.querySelector('#image-name').textContent = image.name;
    document.querySelector('#image-meta').textContent = imageMeta(image);
    imageDialog.setAttribute('aria-label', `查看图片 ${image.name}`);
    imageDialog.showModal();
  }

  function updateSend() {
    sendButton.disabled = frame.classList.contains('is-generating')
      || draftImages.some(image => image.state === 'loading')
      || (!input.value.trim() && draftImages.length === 0);
  }

  function renderDraftImages() {
    attachmentTray.hidden = draftImages.length === 0;
    attachButton.classList.toggle('has-attachments', draftImages.length > 0);
    attachButton.title = draftImages.length ? `添加图片 · 已选 ${draftImages.length} 张` : '添加图片，也可拖放或粘贴';
    attachmentTray.replaceChildren(...draftImages.map(image => {
      const tile = el('div', 'draft-image');
      tile.setAttribute('role', 'listitem');
      tile.dataset.state = image.state;
      const preview = el('button', 'draft-image-preview');
      preview.type = 'button';
      preview.disabled = image.state === 'loading';
      preview.setAttribute('aria-label', `预览 ${image.name}`);
      if (image.state === 'loading') preview.append(el('span', 'progress-indicator'));
      else {
        const img = el('img');
        img.src = image.src;
        img.alt = image.name;
        preview.append(img);
        preview.addEventListener('click', () => openImage(image));
      }
      const name = el('span', 'draft-image-name', image.state === 'loading' ? '读取中…' : image.name);
      name.title = `${image.name}\n${imageMeta(image)}`;
      const remove = el('button', 'icon remove-image');
      remove.type = 'button';
      remove.setAttribute('aria-label', `移除 ${image.name}`);
      remove.title = '移除图片';
      remove.append(icon('close'));
      remove.addEventListener('click', () => {
        draftImages = draftImages.filter(candidate => candidate.id !== image.id);
        if (objectUrls.delete(image.src)) URL.revokeObjectURL(image.src);
        renderDraftImages();
        input.focus();
        announce(`已移除 ${image.name}，剩余 ${draftImages.length} 张图片。`);
      });
      tile.append(preview, name, remove);
      return tile;
    }));
    updateSend();
  }

  function showAttachmentError(text) {
    attachmentFeedback.textContent = text;
    attachmentFeedback.hidden = !text;
    if (text) announce(text);
  }

  function addImageFiles(files) {
    const selected = [...files];
    if (!selected.length) return;
    showAttachmentError('');
    const invalid = [];
    for (const file of selected) {
      if (!file.type.startsWith('image/')) { invalid.push(file.name); continue; }
      const src = URL.createObjectURL(file);
      objectUrls.add(src);
      const image = { id: ++nextImageId, name: file.name, src, mime: file.type, size: file.size, state: 'loading' };
      draftImages.push(image);
      const probe = new Image();
      probe.onload = () => {
        if (!draftImages.includes(image)) return;
        image.width = probe.naturalWidth;
        image.height = probe.naturalHeight;
        image.state = 'ready';
        renderDraftImages();
        announce(`已添加 ${image.name}，共 ${draftImages.length} 张图片。`);
      };
      probe.onerror = () => {
        if (!draftImages.includes(image)) return;
        draftImages = draftImages.filter(candidate => candidate !== image);
        objectUrls.delete(src);
        URL.revokeObjectURL(src);
        renderDraftImages();
        showAttachmentError(`无法读取 ${file.name}。请选择浏览器可显示的图片。`);
      };
      probe.src = src;
    }
    renderDraftImages();
    if (invalid.length) showAttachmentError(`未添加 ${invalid.join('、')}：请选择图片文件。`);
  }

  function loadSampleImages() {
    for (const image of SAMPLE_IMAGES) {
      if (!draftImages.some(candidate => candidate.src === image.src)) {
        draftImages.push({ ...image, id: ++nextImageId, state: 'ready' });
      }
    }
    renderDraftImages();
    announce('已添加两张示例图片，可以发送或移除。');
  }

  function userMessage(spec) {
    const row = el('article', 'stream-item user-row');
    row.setAttribute('aria-label', '用户消息');
    const bubble = el('div', 'user-bubble');
    if (spec.source) bubble.append(el('p', 'user-message-text', spec.source));
    if (spec.images?.length) {
      bubble.classList.add('has-images');
      const gallery = el('div', 'user-images');
      gallery.classList.toggle('single-image', spec.images.length === 1);
      for (const image of spec.images) {
        const figure = el('figure', 'message-image');
        const button = el('button', 'message-image-open');
        button.type = 'button';
        button.setAttribute('aria-label', `查看 ${image.name}`);
        button.title = '查看原图';
        const img = el('img');
        img.src = image.src;
        img.alt = image.name;
        button.append(img);
        button.addEventListener('click', () => openImage(image));
        const caption = el('figcaption');
        const name = el('span', 'image-filename', image.name);
        name.title = image.name;
        caption.title = imageMeta(image);
        caption.append(name, el('span', 'image-file-meta', imageMeta(image)));
        figure.append(button, caption);
        gallery.append(figure);
      }
      bubble.append(gallery);
    }
    row.append(bubble);
    return row;
  }

  function setImageLayout(wanted, updateUrl = false) {
    const index = IMAGE_LAYOUTS.findIndex(layout => layout.key === wanted);
    const layout = IMAGE_LAYOUTS[index < 0 ? 0 : index];
    root.dataset.imageLayout = layout.key;
    document.querySelector('#variant-label').textContent = layout.label;
    if (updateUrl) {
      try {
        const url = new URL(location.href);
        url.searchParams.set('variant', layout.key);
        history.replaceState(null, '', url);
      } catch { /* Local-file previews can restrict history changes. */ }
    }
    requestAnimationFrame(updateJump);
  }

  function cycleImageLayout(direction) {
    const current = IMAGE_LAYOUTS.findIndex(layout => layout.key === root.dataset.imageLayout);
    setImageLayout(IMAGE_LAYOUTS[(current + direction + IMAGE_LAYOUTS.length) % IMAGE_LAYOUTS.length].key, true);
  }

  function copyButton(source, label) {
    const button = el('button', 'icon copy-button');
    button.type = 'button';
    button.title = label;
    button.setAttribute('aria-label', label);
    button.append(icon('copy'));
    button.addEventListener('click', async () => {
      try {
        if (!navigator.clipboard?.writeText) throw new Error('Clipboard unavailable');
        await navigator.clipboard.writeText(source);
        button.parentElement.querySelector('.copy-feedback')?.remove();
        button.replaceChildren(icon('check'));
        button.title = '已复制';
        button.setAttribute('aria-label', '已复制');
        announce('已复制完整原文。');
        setTimeout(() => {
          button.replaceChildren(icon('copy'));
          button.title = label;
          button.setAttribute('aria-label', label);
        }, 1600);
      } catch {
        button.title = '复制不可用，请选择文本后使用系统复制';
        button.setAttribute('aria-label', button.title);
        if (!button.parentElement.querySelector('.copy-feedback')) {
          button.before(el('span', 'copy-feedback', '复制不可用'));
        }
        announce(button.title);
      }
    });
    return button;
  }

  function stateBadge(state, iconOnly = false) {
    const descriptor = STATES[state];
    const badge = el('span', iconOnly ? 'info-state info-state-icon' : 'info-state');
    if (descriptor.icon) badge.append(icon(descriptor.icon));
    else badge.append(el('span', 'progress-indicator'));
    if (iconOnly) {
      badge.title = descriptor.label;
      badge.setAttribute('role', 'img');
      badge.setAttribute('aria-label', descriptor.label);
    } else badge.append(el('span', '', descriptor.label));
    return badge;
  }

  function appendSource(target, source, format) {
    if (format !== 'json' && format !== 'incomplete-json' && format !== 'code') {
      target.textContent = source;
      return;
    }
    const tokens = /"(?:\\.|[^"\\])*"\s*:|\b(?:pub|fn|let|const|return|struct|use|async|await|true|false|null)\b/g;
    let offset = 0;
    for (const match of source.matchAll(tokens)) {
      target.append(document.createTextNode(source.slice(offset, match.index)));
      target.append(el('span', match[0].startsWith('"') ? 'syntax-key' : 'syntax-keyword', match[0]));
      offset = match.index + match[0].length;
    }
    target.append(document.createTextNode(source.slice(offset)));
  }

  function payload(section) {
    const wrapper = el('section', 'payload');
    if (section.format === 'thinking') wrapper.classList.add('thinking-payload');
    const heading = el('div', 'payload-head');
    if (section.label) heading.append(el('span', '', section.label));
    const formatNames = { json: 'JSON', 'incomplete-json': 'JSON · 接收中', code: 'Code', terminal: 'Terminal' };
    heading.append(el('span', 'payload-type', formatNames[section.format] || ''));
    heading.append(copyButton(section.source, `复制${section.label || '思考原文'}`));
    const filled = ['json', 'incomplete-json', 'code', 'terminal'].includes(section.format);
    const content = el(filled ? 'pre' : 'div', filled ? 'payload-panel' : 'payload-plain');
    if (section.format === 'thinking') content.classList.add('thought-text');
    if (section.error) content.classList.add('payload-error');
    content.dataset.format = section.format;
    appendSource(content, section.source, section.format);
    wrapper.append(heading, content);
    return wrapper;
  }

  function information(spec) {
    const detail = el('details', 'stream-item information');
    detail.dataset.kind = spec.kind;
    if (spec.state) detail.dataset.state = spec.state;
    detail.open = Boolean(spec.open);
    const heading = el('summary', 'info-header');
    heading.append(icon('chevron', 'disclosure'), icon(spec.icon || (spec.kind === 'terminal' ? 'terminal' : 'tool')));
    const text = el('span', 'info-text');
    text.append(el('span', 'info-label', spec.title));
    if (spec.summary) {
      const summary = el('span', 'info-summary', spec.summary);
      summary.title = spec.summary;
      text.append(summary);
    }
    heading.append(text);
    if (spec.state) heading.append(stateBadge(spec.state, spec.kind === 'tool' || spec.kind === 'terminal'));
    const label = [spec.title, spec.summary, spec.state && STATES[spec.state].label].filter(Boolean).join('，');
    heading.setAttribute('aria-label', label);
    heading.setAttribute('aria-expanded', String(detail.open));
    const body = el('div', 'info-body');
    body.append(...spec.sections.map(payload));
    if (spec.hint) body.append(el('p', 'payload-hint', spec.hint));
    detail.append(heading, body);
    detail.addEventListener('toggle', () => {
      heading.setAttribute('aria-expanded', String(detail.open));
      syncDisclosure();
      updateJump();
    });
    return detail;
  }

  function fileLink(path) {
    const button = el('button', 'file-link');
    button.type = 'button';
    button.append(icon('file'), document.createTextNode(path));
    button.setAttribute('aria-label', `打开文件 ${path}`);
    button.addEventListener('click', () => {
      if (window.WorkspaceLayout.openFile(path)) return;
      if (!frame.classList.contains('is-split')) toggleSplit();
      announce(`已打开文件面板：${path}`);
    });
    return button;
  }

  function appendParts(node, parts) {
    for (const part of parts) {
      if (typeof part === 'string') node.append(document.createTextNode(part));
      else if (part.file) node.append(fileLink(part.file));
      else if (part.code) node.append(el('code', '', part.code));
    }
  }

  function prose(spec) {
    const row = el('article', 'stream-item prose-row');
    row.setAttribute('aria-label', '助手消息');
    const blocks = spec.blocks || [{ type: 'p', parts: [spec.source] }];
    for (const block of blocks) {
      if (block.type === 'payload') row.append(payload(block));
      else if (block.type === 'list') {
        const list = el('ul');
        list.append(...block.items.map(text => el('li', '', text)));
        row.append(list);
      } else {
        const node = el(block.type === 'quote' ? 'blockquote' : block.type);
        if (block.parts) appendParts(node, block.parts);
        else node.textContent = block.text;
        row.append(node);
      }
    }
    const actions = el('div', 'prose-actions');
    actions.append(copyButton(spec.source, spec.copyLabel || '复制助手消息'));
    row.append(actions);
    return row;
  }

  function event(spec) {
    const row = el('article', 'stream-item event');
    row.dataset.kind = spec.kind;
    if (spec.severity) row.dataset.severity = spec.severity;
    if (spec.state) row.dataset.state = spec.state;
    row.setAttribute('aria-label', spec.title);
    row.append(icon(spec.icon || 'info'));
    const body = el('div', 'event-block');
    const heading = el('div', 'event-copy');
    heading.append(el('span', 'event-label', spec.title));
    if (spec.value) heading.append(el('span', 'event-value', spec.value));
    if (spec.state) heading.append(stateBadge(spec.state));
    body.append(heading);
    if (spec.kind === 'raw') body.append(payload({ label: '内容', format: 'json', source: spec.source }));
    else if (spec.source) body.append(el('p', 'event-text', spec.source));
    if (spec.action === 'retry') {
      const actions = el('div', 'event-actions');
      const button = el('button', 'text-action', '重试');
      button.addEventListener('click', () => {
        button.disabled = true;
        button.textContent = '重试中';
        body.querySelector('.event-text').textContent = '正在尝试恢复连接。';
        setTimeout(() => {
          row.dataset.severity = 'info';
          row.querySelector('.event-label').textContent = '连接已恢复';
          body.querySelector('.event-text').textContent = '连接恢复成功，可以继续输入。';
          row.setAttribute('aria-label', '连接已恢复');
          row.querySelector('svg').replaceWith(icon('check'));
          actions.remove();
          announce('连接恢复状态预览已完成。');
        }, 900);
      });
      actions.append(button);
      body.append(actions);
    }
    if (spec.kind === 'image') {
      const figure = el('figure', 'image-attachment');
      const button = el('button');
      button.setAttribute('aria-label', '查看工作台截图');
      const img = el('img');
      img.src = 'stream-m3-assets/workspace-reference.png';
      img.alt = 'MiniPi 工作台参考截图的缩略图';
      img.width = 120;
      img.height = 84;
      button.append(img);
      button.addEventListener('click', () => openImage(SAMPLE_IMAGES[0]));
      const caption = el('figcaption');
      caption.append(document.createTextNode('工作台截图.png'), el('span', '', 'image/png'));
      figure.append(button, caption);
      body.append(figure);
    }
    row.append(body);
    return row;
  }

  function placeholder() {
    const node = el('div', 'stream-item stream-placeholder');
    node.setAttribute('aria-label', '正在思考');
    node.append(el('span', 'progress-indicator'), el('span', '', '正在思考'));
    return node;
  }

  function render(spec) {
    switch (spec.kind) {
      case 'user': return userMessage(spec);
      case 'assistant': return prose(spec);
      case 'tool': case 'terminal': case 'thinking': return information(spec);
      case 'placeholder': return placeholder();
      case 'entries': return window.EntriesPreview.mount(spec.inventory, { el, icon, copyButton, payload, prose, userMessage, information, event, announce, updateJump, syncDisclosure });
      case 'subagents': return window.SubagentsPreview.mount({ el, icon, copyButton, payload, prose, announce, updateJump, syncDisclosure });
      default: return event(spec);
    }
  }

  function updateJump() {
    jumpButton.hidden = viewport.scrollHeight - viewport.clientHeight - viewport.scrollTop < 32;
  }

  function syncDisclosure() {
    if (scenePicker.value === 'subagents') {
      const state = window.SubagentsPreview.disclosureState();
      disclosureToggle.textContent = state.expanded ? '收起层级' : '展开层级';
      disclosureToggle.disabled = !state.available;
      disclosureToggle.setAttribute('aria-pressed', String(state.expanded));
      return;
    }
    disclosureToggle.disabled = false;
    const details = [...stream.querySelectorAll('details')];
    const expanded = details.length > 0 && details.every(node => node.open);
    disclosureToggle.textContent = expanded ? '收起详情' : '展开详情';
    disclosureToggle.setAttribute('aria-pressed', String(expanded));
  }

  function selectScene(value) {
    clearTimeout(generationTimer);
    setGenerating(false);
    frame.classList.remove('is-empty');
    document.querySelector('#empty-toggle').setAttribute('aria-pressed', 'false');
    const name = Object.hasOwn(SCENES, value) ? value : 'conversation';
    const scene = SCENES[name];
    scenePicker.value = name;
    root.dataset.scene = name;
    window.SubagentsPreview.deactivate();
    window.EntriesPreview.deactivate();
    window.WorkspaceLayout.mount(name, { render, el, announce });
    document.querySelector('#subagent-demo-controls').hidden = name !== 'subagents';
    document.querySelector('#sa-layout-controls').hidden = name !== 'subagents';
    document.querySelector('#sample-images').hidden = ['workspace', 'subagents', 'tools', 'entries', 'custom'].includes(name);
    document.querySelector('.image-variant-switcher').hidden = name !== 'images';
    document.querySelector('#preview-instructions').textContent = name === 'workspace'
      ? '虚构项目 Moss Notes · 拖动分隔线调整布局；右侧切换文件与子代理。终端与回复均为演示。'
      : ['entries', 'custom'].includes(name)
      ? '每种类型可选择展示方式；切到会话效果查看整体布局。JSON 与样例说明仅用于设计审阅。'
      : name === 'subagents'
      ? '切换 A / B 比较 Dock 与侧栏布局。拖动分隔线调整面板大小。'
      : name === 'tools'
        ? '点击工具行展开输入与输出；复制按钮保留完整原文。悬停摘要或状态图标可查看完整内容。'
        : name === 'overview'
          ? '展开工具查看输入与输出，或打开设计对照切换场景。Enter 发送演示消息，Shift + Enter 换行。'
        : '添加图片后可单独发送，也可附上文字。Enter 发送，Shift + Enter 换行。';
    stream.replaceChildren(...scene.items.map(render));
    document.querySelector('#session-tab-title').textContent = scene.title;
    window.SubagentsPreview.attach();
    viewport.scrollTop = 0;
    syncDisclosure();
    requestAnimationFrame(updateJump);
  }

  function describe() {
    document.querySelector('#preview-state').textContent = (root.dataset.theme === 'dark' ? '深色' : '浅色') + ' / ' + (frame.classList.contains('is-split') ? '分屏' : '单面板') + (frame.classList.contains('show-files') ? ' / 文件栏' : '') + (frame.classList.contains('is-generating') ? ' / 生成中' : '');
  }

  function applyAccent() {
    const palette = window.PreviewAppearance.palette(preset, root.dataset.theme);
    ['--primary', '--on-primary', '--container', '--on-container'].forEach((key, index) => root.style.setProperty(key, palette[index]));
    document.querySelectorAll('.swatch').forEach(button => {
      const selected = button.dataset.preset === preset;
      button.setAttribute('aria-pressed', String(selected));
      button.querySelector('span').replaceChildren(...(selected ? [icon('check')] : []));
    });
    document.dispatchEvent(new CustomEvent('preview-appearance-change'));
  }

  function setTheme(wanted) {
    appearanceMode = ['light', 'dark', 'system'].includes(wanted) ? wanted : 'system';
    root.dataset.theme = appearanceMode === 'system' ? (systemTheme.matches ? 'dark' : 'light') : appearanceMode;
    document.querySelectorAll('[data-mode]').forEach(button => button.setAttribute('aria-pressed', String(button.dataset.mode === root.dataset.theme)));
    document.querySelectorAll('[data-mode-tile]').forEach(tile => tile.setAttribute('aria-pressed', String(tile.dataset.modeTile === appearanceMode)));
    applyAccent();
    describe();
  }

  function toggleSplit() {
    if (window.WorkspaceLayout.active) { window.WorkspaceLayout.toggleSecondary(); return; }
    const split = frame.classList.toggle('is-split');
    document.querySelector('#split-toggle').setAttribute('aria-pressed', String(split));
    if (!split) document.querySelector('#file-tab').setAttribute('aria-selected', 'false');
    describe();
    requestAnimationFrame(updateJump);
  }

  function toggleFiles() {
    if (window.WorkspaceLayout.active) { window.WorkspaceLayout.toggleDrawer('files'); return; }
    const on = frame.classList.toggle('show-files');
    document.querySelector('#files-toggle').setAttribute('aria-pressed', String(on));
    document.querySelector('#native-files-toggle').classList.toggle('selected', on);
    describe();
  }

  function setGenerating(on) {
    frame.classList.toggle('is-generating', on);
    document.querySelector('#generating-toggle').setAttribute('aria-pressed', String(on));
    document.querySelector('#session-tab-status').hidden = !on;
    stream.querySelector('[data-live-placeholder]')?.remove();
    if (on) {
      const node = placeholder();
      node.dataset.livePlaceholder = 'true';
      stream.append(node);
    }
    updateSend();
    describe();
    requestAnimationFrame(updateJump);
  }

  function sendSample() {
    if (sendButton.disabled) return;
    const images = draftImages.map(image => ({ ...image }));
    stream.append(render({ kind: 'user', source: input.value, images }));
    draftImages = [];
    input.value = '';
    renderDraftImages();
    showAttachmentError('');
    setGenerating(true);
    input.focus();
    viewport.scrollTop = viewport.scrollHeight;
    generationTimer = setTimeout(() => {
      setGenerating(false);
      stream.append(prose({ kind: 'assistant', source: images.length ? `本地预览已收到 ${images.length} 张图片。点击消息里的图片可查看原图。` : '已收到这条消息。' }));
      viewport.scrollTop = viewport.scrollHeight;
      announce('输入和回复状态预览已完成。');
    }, 1100);
  }

  // One appearance owner serves both the workspace controls and settings dialog.
  window.WorkspaceAppearance = {
    presets: SEEDS,
    getState: () => ({ mode: appearanceMode, preset, resolved: root.dataset.theme }),
    setTheme,
    setPreset(name) { if (SEEDS.some(([value]) => value === name)) { preset = name; applyAccent(); } },
  };
  document.querySelectorAll('[data-mode]').forEach(button => button.addEventListener('click', () => setTheme(button.dataset.mode)));
  document.querySelectorAll('[data-mode-tile]').forEach(button => button.addEventListener('click', () => setTheme(button.dataset.modeTile)));
  systemTheme.addEventListener('change', () => { if (appearanceMode === 'system') setTheme('system'); });
  document.addEventListener('keydown', event => {
    if ((event.key === 'ArrowLeft' || event.key === 'ArrowRight')
      && root.dataset.scene === 'images'
      && !document.querySelector('dialog[open]')
      && !event.target.closest('input, textarea, select, button, [contenteditable="true"]')) {
      event.preventDefault();
      cycleImageLayout(event.key === 'ArrowLeft' ? -1 : 1);
    }
  });
  document.querySelector('#split-toggle').addEventListener('click', toggleSplit);
  document.querySelector('#native-split-toggle').addEventListener('click', toggleSplit);
  document.querySelector('#files-toggle').addEventListener('click', toggleFiles);
  document.querySelector('#native-files-toggle').addEventListener('click', toggleFiles);
  document.querySelector('#file-tab').addEventListener('click', () => {
    if (window.WorkspaceLayout.openFile('README.md')) return;
    if (!frame.classList.contains('is-split')) toggleSplit();
  });
  document.querySelector('#native-sessions-toggle').addEventListener('click', () => {
    frame.classList.toggle(innerWidth <= 900 ? 'mobile-rail-open' : 'rail-collapsed');
  });
  document.querySelector('#empty-toggle').addEventListener('click', () => {
    const on = frame.classList.toggle('is-empty');
    document.querySelector('#empty-toggle').setAttribute('aria-pressed', String(on));
  });
  document.querySelector('#notices-toggle').addEventListener('click', () => {
    const on = frame.classList.toggle('show-notices');
    document.querySelector('#notices-toggle').setAttribute('aria-pressed', String(on));
  });
  document.querySelector('#generating-toggle').addEventListener('click', () => {
    clearTimeout(generationTimer);
    setGenerating(!frame.classList.contains('is-generating'));
  });
  document.querySelector('.composer-actions .stop').addEventListener('click', () => {
    clearTimeout(generationTimer);
    setGenerating(false);
    announce('已停止生成状态预览。');
  });
  input.addEventListener('input', updateSend);
  attachButton.addEventListener('click', () => imagePicker.click());
  imagePicker.addEventListener('change', () => { addImageFiles(imagePicker.files); imagePicker.value = ''; input.focus(); });
  composer.addEventListener('paste', event => {
    const files = [...(event.clipboardData?.items || [])]
      .filter(item => item.kind === 'file' && item.type.startsWith('image/'))
      .map(item => item.getAsFile()).filter(Boolean);
    if (files.length) {
      event.preventDefault();
      addImageFiles(files);
      const text = event.clipboardData.getData('text/plain');
      if (text) {
        input.setRangeText(text, input.selectionStart, input.selectionEnd, 'end');
        updateSend();
      }
      input.focus();
    }
  });
  composer.addEventListener('dragenter', event => {
    if (!event.dataTransfer.types.includes('Files')) return;
    event.preventDefault();
    dragDepth++;
    composer.classList.add('is-dragging');
  });
  composer.addEventListener('dragover', event => {
    if (!event.dataTransfer.types.includes('Files')) return;
    event.preventDefault();
    event.dataTransfer.dropEffect = 'copy';
  });
  composer.addEventListener('dragleave', () => {
    if (--dragDepth <= 0) { dragDepth = 0; composer.classList.remove('is-dragging'); }
  });
  document.addEventListener('drop', event => {
    dragDepth = 0;
    composer.classList.remove('is-dragging');
    if (!event.dataTransfer.types.includes('Files')) return;
    event.preventDefault();
    if (composer.contains(event.target)) { addImageFiles(event.dataTransfer.files); input.focus(); }
  });
  document.addEventListener('dragover', event => {
    if (event.dataTransfer.types.includes('Files')) event.preventDefault();
  });
  document.addEventListener('dragend', () => { dragDepth = 0; composer.classList.remove('is-dragging'); });
  document.querySelector('#sample-images').addEventListener('click', () => { loadSampleImages(); input.focus(); });
  document.querySelector('#variant-previous').addEventListener('click', () => cycleImageLayout(-1));
  document.querySelector('#variant-next').addEventListener('click', () => cycleImageLayout(1));
  input.addEventListener('keydown', event => {
    if (event.key === 'Enter' && !event.shiftKey && !event.isComposing) {
      event.preventDefault();
      sendSample();
    }
  });
  sendButton.addEventListener('click', sendSample);
  scenePicker.addEventListener('change', () => {
    selectScene(scenePicker.value);
    const url = new URL(location.href);
    url.searchParams.set('scene', scenePicker.value);
    history.replaceState(null, '', url);
  });
  disclosureToggle.addEventListener('click', () => {
    const expanded = disclosureToggle.getAttribute('aria-pressed') === 'true';
    if (scenePicker.value === 'subagents') {
      window.SubagentsPreview.setExpanded(!expanded);
      syncDisclosure();
      return;
    }
    stream.querySelectorAll('details').forEach(node => { node.open = !expanded; });
    syncDisclosure();
    requestAnimationFrame(updateJump);
  });
  viewport.addEventListener('scroll', updateJump, { passive: true });
  new ResizeObserver(updateJump).observe(viewport);
  jumpButton.addEventListener('click', () => { viewport.scrollTop = viewport.scrollHeight; updateJump(); });
  document.querySelector('#image-close').addEventListener('click', () => imageDialog.close());
  imageDialog.addEventListener('click', event => {
    const bounds = imageDialog.getBoundingClientRect();
    if (event.target === imageDialog && (event.clientX < bounds.left || event.clientX > bounds.right || event.clientY < bounds.top || event.clientY > bounds.bottom)) imageDialog.close();
  });
  window.addEventListener('pagehide', event => {
    if (event.persisted) return;
    objectUrls.forEach(src => URL.revokeObjectURL(src));
  });
  document.querySelectorAll('.toast-close').forEach(button => button.addEventListener('click', () => button.closest('.toast').remove()));
  document.querySelector('.empty-actions .new-session').addEventListener('click', () => selectScene('conversation'));
  document.querySelector('.empty-actions .outline-btn').addEventListener('click', toggleFiles);

  if (SEEDS.some(([name]) => name === params.get('accent'))) preset = params.get('accent');
  setImageLayout(params.get('variant'));
  setTheme(params.get('theme') || 'dark');
  selectScene(params.get('scene') || 'workspace');
  if (['entries', 'custom', 'types', 'states', 'notices'].includes(scenePicker.value)) document.querySelector('.design-controls').open = true;
  if (scenePicker.value === 'images' && params.get('draft') !== '0') {
    loadSampleImages();
    input.value = '按参考图调整标签筛选，保留输入内容。';
    updateSend();
  }
  if (params.get('split') === '1') toggleSplit();
  if (params.get('files') === '1') toggleFiles();
  if (params.get('expand') === '1') disclosureToggle.click();
  if (params.get('generating') === '1') setGenerating(true);
  if (params.get('notices') === '1') document.querySelector('#notices-toggle').click();
})();
