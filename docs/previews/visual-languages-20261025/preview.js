/* Browser-only fixtures. No requests, commands, or model calls leave this preview. */
'use strict';
const $ = (s, base = document) => base.querySelector(s);
const $$ = (s, base = document) => [...base.querySelectorAll(s)];
const icons = {
  folder:'M3 7V5h6l2 2h10v13H3Z', file:'M6 3h8l4 4v14H6ZM14 3v5h5',
  plus:'M12 5v14M5 12h14', x:'m6 6 12 12M18 6 6 18', search:'M10 17a7 7 0 1 0 0-14 7 7 0 0 0 0 14Zm5-2 6 6',
  sidebar:'M3 4h18v16H3ZM9 4v16', panel:'M3 4h18v16H3ZM15 4v16', columns:'M3 4h18v16H3ZM12 4v16',
  branch:'M7 7v10M17 7v3c0 4-10 1-10 5M7 3a2 2 0 1 0 0 4 2 2 0 0 0 0-4ZM7 17a2 2 0 1 0 0 4 2 2 0 0 0 0-4ZM17 3a2 2 0 1 0 0 4 2 2 0 0 0 0-4Z',
  agent:'M5 8h14v12H5ZM12 4v4M9 12v3M15 12v3M2 12v4M22 12v4M9 4h3',
  spark:'m12 3 2.4 6.6L21 12l-6.6 2.4L12 21l-2.4-6.6L3 12l6.6-2.4Z',
  settings:'m9 3 6 0 1 3 3 1 2 5-2 5-3 1-1 3H9l-1-3-3-1-2-5 2-5 3-1ZM12 8a4 4 0 1 0 0 8 4 4 0 0 0 0-8Z',
  chevron:'m9 5 7 7-7 7', 'arrow-up':'M12 19V5m-6 6 6-6 6 6', arrow:'M5 12h14m-6-6 6 6-6 6',
  paperclip:'m8 13 7-7a3 3 0 0 1 4 4l-9 9a5 5 0 0 1-7-7l9-9m-5 12 8-8',
  check:'m5 12 4 4L19 6', copy:'M9 8h11v13H9ZM5 16H3V3h12v2',
  terminal:'m5 7 5 5-5 5M13 17h6', stop:'M6 6h12v12H6Z', more:'M5 12h.01M12 12h.01M19 12h.01',
  monitor:'M3 4h18v13H3ZM12 17v4M8 21h8', info:'M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18ZM12 10v7M12 7h.01',
  sliders:'M4 7h9m4 0h3M4 17h3m4 0h9M13 4v6M7 14v6',
  maximize:'M8 3H3v5m13-5h5v5M3 16v5h5m8 0h5v-5',
  context:'M12 3a9 9 0 1 0 9 9h-9ZM15 3v6h6', chat:'M4 4h16v13H9l-5 4Z',
  clock:'M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18ZM12 7v5l3 2',
};
function icon(name) { return `<svg class="icon" viewBox="0 0 24 24" aria-hidden="true"><path d="${icons[name] || icons.file}"/></svg>`; }
function hydrateIcons(base = document) { $$('[data-icon]', base).forEach(el => { el.innerHTML = icon(el.dataset.icon); }); }
function esc(value) { return String(value).replace(/[&<>"']/g, c => ({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c])); }
const designInfo = {
  graphite:{name:'Graphite',title:'精密工作台',description:'把界面收敛为细线、文字与明确的状态。中性的石墨色承托内容，多会话并行时仍然保持清晰。',surface:'石墨黑 / 冷灰 / 哑光表面',type:'系统无衬线，14px 正文，紧凑工具栏',space:'连续工作区、细分栏、紧凑导航',fit:'长时间编码、多会话并行、信息密度优先'},
  paper:{name:'Paper',title:'编辑室',description:'把对话当作一份正在共同编辑的文稿。用暖纸色、留白和文稿标题建立阅读节奏，操作退到内容边缘。',surface:'暖纸白 / 米灰 / 墨色文字',type:'宋体文稿标题，系统无衬线正文',space:'平面布局、文稿分隔、安静的工具边栏',fit:'长对话阅读、方案讨论、文档与代码审阅'},
  studio:{name:'Studio',title:'分层画布',description:'将导航、会话和工具放在三个明确的空间层级。独立会话页共享一张工作画布，切换任务时更容易保持位置感。',surface:'冷白 / 雾灰画布 / 深色工具轨道',type:'清晰的系统字体，轻重区分层级',space:'快捷工具轨道、独立会话页、轻量侧栏',fit:'多项目切换、同时推进任务、清晰的空间分组'},
  quiet:{name:'Quiet',title:'清晰对话',description:'让消息本身构成对话。提问靠右、窄幅收拢；回复沿左侧阅读线展开。输入区与工具控件嵌在各自容器中，通过小圆角、细边界与相邻底色区分层级。',surface:'中性浅灰 / 柔和深灰；不透明的嵌套表面，克制的明暗差',type:'系统无衬线，14px 正文，常规字重',space:'空间区分消息、收拢辅助信息、按阅读宽度切换分栏',fit:'长时间对话、复杂工具记录、保留完整操作的日常工作'},
};
let currentDesign = 'quiet';
let appearance = 'light';
let accent = '#7498ee';
let activePane = 0;
let inspectorTab = 'agents';
let inspectorScope = 'all';
let selectedAgent = 'audit';
let selectedFile = 'controls';
let sessionSerial = 0;
let toastTimer;
let modalTrigger;
let modalCommit = null;
const root = document.documentElement;
const app = $('#app');
const modal = $('#modal');
const projects = [
  {id:'minipi',name:'minipi-ui',expanded:true,workspaces:[{id:'self',name:'自我迭代'},{id:'default',name:'Default'}]},
  {id:'eidolon',name:'eidolon-sc',expanded:true,workspaces:[{id:'eidolon-default',name:'Default'}]},
];
let currentWorkspace = 'self';
const workspaces = new Map();
function makeTab(id,label,kind,running=false) { return {id,label,kind,running,draft:'',messages:[],queue:[],attachments:[],model:'GPT-6.1 Sol',thinking:'极高',scroll:0,openDetails:[],result:'',file:null}; }
workspaces.set('self',{groups:[{active:'ui',tabs:[makeTab('main','主线','plan'),makeTab('ui','UI 整理','audit',true)]},{active:'crew',tabs:[makeTab('crew','pi-crew 适配','crew'),makeTab('package','应用打包','package'),makeTab('subagent','subagent 优化','subagent')]}]});
function ws() { return workspaces.get(currentWorkspace); }
function tab(pane) { const g=ws().groups[pane]; return g.tabs.find(t=>t.id===g.active); }
function projectForWorkspace(id) { return projects.find(p=>p.workspaces.some(w=>w.id===id)); }
function workspaceName() { return projectForWorkspace(currentWorkspace).workspaces.find(w=>w.id===currentWorkspace).name; }

/* Accent mapping keeps raw user color for the commitment, readable tonal ink for text. */
function rgb(hex) { if(hex.length===4)hex='#'+[...hex.slice(1)].map(c=>c+c).join('');return [1,3,5].map(i=>parseInt(hex.slice(i,i+2),16)); }
function lum(c) { const v=c.map(x=>{x/=255;return x<=.04045?x/12.92:((x+.055)/1.055)**2.4;});return .2126*v[0]+.7152*v[1]+.0722*v[2]; }
function contrast(a,b) { const l=[lum(a),lum(b)].sort((a,b)=>b-a);return (l[0]+.05)/(l[1]+.05); }
function mix(a,b,t) { return a.map((x,i)=>Math.round(x*(1-t)+b[i]*t)); }
function cssRGB(c) { return `rgb(${c.join(', ')})`; }
function setAccent(hex) {
  if(!/^#[\da-f]{6}$/i.test(hex)) return;
  accent=hex.toLowerCase();
  const theme=getComputedStyle(root);
  const c=rgb(accent), dark=theme.colorScheme==='dark';
  const bg=rgb(theme.getPropertyValue('--pane').trim());
  const soft=mix(bg,c,dark?.17:.12);
  let ink=c;
  const target=dark?[255,255,255]:[0,0,0];
  for(let t=0;t<=1 && Math.min(contrast(ink,bg),contrast(ink,soft))<5;t+=.025) ink=mix(c,target,t);
  root.style.setProperty('--accent',accent);
  root.style.setProperty('--accent-ink',cssRGB(ink));
  root.style.setProperty('--accent-soft',cssRGB(soft));
  root.style.setProperty('--on-accent',contrast(c,[255,255,255])>=contrast(c,[0,0,0])?'#ffffff':'#000000');
  $('#accent-picker').value=accent;
  $$('.swatch').forEach(b=>b.setAttribute('aria-pressed',String(b.dataset.accent===accent)));
}
function updatePreviewURL() {
  try { const u=new URL(location.href);u.searchParams.set('design',currentDesign);u.searchParams.set('appearance',appearance);history.replaceState(null,'',u); } catch {}
}
function setAppearance(value) {
  if(!['light','dark'].includes(value))return;
  appearance=value;root.dataset.appearance=value;setAccent(accent);
  $('#appearance-label').textContent=value==='dark'?'深色':'浅色';
  $('#quiet-appearance').setAttribute('aria-pressed',String(value==='dark'));
  $('#quiet-appearance').setAttribute('aria-label',value==='dark'?'切换到浅色外观':'切换到深色外观');
  updatePreviewURL();
}
function setDesign(name) {
  if(!designInfo[name]) return;
  currentDesign=name; root.dataset.design=name; setAccent(accent);
  $$('.design-switch [data-design-choice]').forEach(b=>b.setAttribute('aria-pressed',String(b.dataset.designChoice===name)));
  $('#design-status').textContent=designInfo[name].name;
  renderComposer(0);renderComposer(1);syncPaneMode();updatePreviewURL();
  announce(`${designInfo[name].name}，${designInfo[name].title}`);
}
function announce(text) { $('#announcement').textContent=text; }
function toast(text) { clearTimeout(toastTimer);$('#toast').textContent=text;$('#toast').hidden=false;toastTimer=setTimeout(()=>$('#toast').hidden=true,2400); }

function renderNavigation() {
  $('#project-list').innerHTML=projects.map(p=>`<div class="project"><div class="project-heading"><button class="project-button" data-project="${p.id}" aria-expanded="${p.expanded}">${icon('folder')}<span>${esc(p.name)}</span></button><button class="icon-button" data-new-workspace="${p.id}" aria-label="在 ${esc(p.name)} 新建工作区" title="新建工作区">${icon('plus')}</button></div><div class="workspace-items" ${p.expanded?'':'hidden'}>${p.workspaces.map(w=>`<button class="workspace-button" data-workspace="${w.id}" ${w.id===currentWorkspace?'aria-current="page"':''}>${icon(w.id==='self'?'branch':'chat')}<span>${esc(w.name)}</span><span class="workspace-count">${w.id==='self'?'5':'1'}</span></button>`).join('')}</div></div>`).join('');
  $$('.current-workspace').forEach(e=>e.textContent=workspaceName());
  $$('.path-project').forEach(e=>e.textContent=projectForWorkspace(currentWorkspace).name);
}
function savePane(p) {
  const t=tab(p);t.draft=$(`#draft-${p}`).value;t.scroll=$(`#messages-${p}`).scrollTop;
  t.openDetails=$$('details[open]',$(`#messages-${p}`)).map(e=>e.dataset.detail);
}
function selectTab(p,id) { savePane(p);ws().groups[p].active=id;activePane=p;renderPane(p);renderMobileTabs();if(inspectorScope==='current')renderInspector(); }
function renderTabs(p) {
  const g=ws().groups[p];
  $(`#tabs-${p}`).innerHTML=g.tabs.map(t=>`<div class="session-tab-wrap"><button class="session-tab" role="tab" id="tab-${p}-${t.id}" aria-controls="messages-${p}" aria-selected="${g.active===t.id}" tabindex="${g.active===t.id?0:-1}" data-session="${t.id}" data-group="${p}">${t.running?'<span class="tab-running"></span>':''}${esc(t.label)}</button><button class="tab-close" data-close-session="${t.id}" data-group="${p}" aria-label="关闭 ${esc(t.label)} 标签">${icon('x')}</button></div>`).join('');
  $(`#messages-${p}`).setAttribute('aria-labelledby',`tab-${p}-${g.active}`);
}
function meta(who,time) { return `<div class="message-meta"><span class="avatar ${who==='MiniPi'?'pi':''}">${who==='MiniPi'?'π':'T'}</span><strong>${who}</strong><span>${who==='MiniPi'?'助手':'你'}</span><time>${time}</time></div>`; }
function userMessage(text,time='11:42') { return `<article class="message user-message" aria-label="你发送的消息">${meta('Texas',time)}<div class="message-content">${esc(text).replace(/\n/g,'<br>')}</div></article>`; }
function activity(label,detail,count,body) { return `<details class="activity" data-detail="${detail}"><summary>${icon('terminal')}<span>${label}</span><span class="activity-count">${count}</span><span class="chevron">${icon('chevron')}</span></summary><div class="activity-body">${body}</div></details>`; }
function activityRow(command,time) { return `<div class="activity-row">${icon('check')}<code>${esc(command)}</code><span>${time}</span></div>`; }
function actions() { return `<div class="message-actions"><button class="icon-button" data-copy-message aria-label="复制这条回复" title="复制回复">${icon('copy')}<span class="quiet-only">复制</span></button><span>示例回复</span></div>`; }
function assistant(body,time='11:43') { return `<article class="message assistant-message" aria-label="助手回复">${meta('MiniPi',time)}<div class="message-content">${body}</div>${actions()}</article>`; }
const audit = () => userMessage('把剩余的按钮样式统一到组件层，保留强调色替换。')+assistant(`
  <h2><span class="classic-only">让每一次操作，回到一致的规则</span><span class="quiet-only">已定位到 4 处按钮样式覆盖</span></h2>
  <p class="lede">已经定位到页面中的样式覆盖。接下来将尺寸、边框和交互状态一起收回共享组件。</p>
  ${activity('检查组件与调用位置','audit-tools','4 个操作',activityRow('read controls.rs','0.2s')+activityRow('rg Button crates/ui-*','0.4s')+activityRow('read appearance.rs','0.1s')+activityRow('cargo test -p ui-component','2.8s'))}
  <table class="audit-table"><thead><tr><th>组件</th><th>使用点</th><th>文件 / 包</th></tr></thead><tbody><tr><td>Icon</td><td>29</td><td>16 / 8</td></tr><tr><td>Select</td><td>5</td><td>5 / 3</td></tr><tr><td>Dock tabs</td><td>2</td><td>2 / 2</td></tr><tr><td>Editor</td><td>2</td><td>2 / 2</td></tr></tbody></table>
  <div class="table-caption">${icon('file')} 组件审计 · 当前工作区示例</div>
  <h3>保留语义，移除页面覆盖</h3><p>“导入资源”和“重新载入”将使用统一的图标、标签与语义尺寸。强调色由主题统一提供。</p>
  <div class="code-block"><div class="code-caption"><span>controls.rs</span><span>样例变更</span></div><pre><span class="code-remove">− .height(34).border_color(custom)</span>\n<span class="code-add">+ .size(Size::Small)</span>\n<span class="code-add">+ .variant(ButtonVariant::Outline)</span></pre></div>
  <div class="result-line">${icon('check')} 155 项回归测试通过 <span class="table-caption">· 样例结果</span></div>
`);
const crew = () => userMessage('检查恢复扫描里的重复锁竞争告警，并验证修复。','11:36')+assistant(`
  <h2><span class="classic-only">恢复流程，已经收敛</span><span class="quiet-only">恢复扫描已修复</span></h2><p class="lede">任务已结束。重复告警来自恢复扫描把可重试的锁竞争当成了异常。</p>
  ${activity('追踪恢复逻辑','crew-tools','3 个操作',activityRow('read recovery.ts','0.2s')+activityRow('inspect run.lock','0.1s')+activityRow('run regression suite','1.4s'))}
  <ul class="check-list"><li>${icon('check')}<span>跳过本轮被占用的任务，留待下次检查</span></li><li>${icon('check')}<span>过滤已完成、失败或取消的运行记录</span></li><li>${icon('check')}<span>保留真正异常的告警与锁内状态复查</span></li></ul>
  <div class="code-block"><div class="code-caption"><span>recovery.ts</span><span>+3 −1</span></div><pre><span class="code-remove">− warn("run is locked");</span>\n<span class="code-add">+ if (isTerminal(run)) continue;</span>\n<span class="code-add">+ if (isLockBusy(error)) {</span>\n<span class="code-add">+   return retryOnNextScan();</span>\n<span class="code-add">+ }</span></pre></div>
  <div class="result-line">${icon('check')} 7 / 7 回归测试通过</div>
  <div class="note-rule">运行中的进程需要重新启动后才能加载修复。这里展示的是设计预览中的样例结果。</div>
  ${activity('执行记录与验证摘要','crew-results','已完成',activityRow('source regression','7/7')+activityRow('bundle regression','7/7'))}
`,'11:40');
function fixture(t) {
  if(t.kind==='audit')return audit();
  if(t.kind==='crew')return crew();
  if(t.kind==='plan')return userMessage('先梳理工作区的任务，再继续推进界面整理。')+assistant('<h2>今天的工作，分成两条线</h2><p>主会话负责界面组件与布局，另一栏检查子代理运行行为。两个会话保留各自的上下文。</p><ul class="check-list"><li>'+icon('check')+'<span>核对按钮、选择器和 Dock 标签的使用点</span></li><li>'+icon('check')+'<span>保留强调色与键盘焦点的统一入口</span></li></ul><p class="lede">切回 UI 整理，可查看组件审计结果。</p>');
  if(t.kind==='package')return userMessage('整理应用打包前需要检查的内容。')+assistant('<h2>打包前的检查清单</h2><p>这一轮先确认资源、版本和启动行为。</p><ul class="check-list"><li>'+icon('check')+'<span>应用图标与语法资源已归档</span></li><li>'+icon('check')+'<span>版本信息与发布说明保持一致</span></li></ul><p class="lede">签名与发布属于后续步骤。此原型不会执行打包或发布命令。</p>');
  if(t.kind==='subagent')return userMessage('把子代理的进度整理得更容易查看。')+assistant('<h2>每个任务，都有清楚的去向</h2><p>右侧列表展示任务当前状态，选中后查看执行步骤和来源会话。</p><p>“查看子会话”将保留独立的标签和输入草稿。可以直接在本预览中体验。</p>');
  if(t.kind==='child')return assistant(`<h2>${esc(t.label)}</h2><p>这是选中子代理的独立会话预览。</p>${activity('任务执行步骤','child-steps','2 个操作',activityRow('read component sources','完成')+activityRow('compare control variants','完成'))}<p class="lede">此标签拥有独立草稿。关闭标签不会修改其他会话。</p>`);
  if(t.kind==='file')return `<article class="message"><div class="message-meta">${icon('file')}<strong>${esc(files[t.file].path)}</strong><span>只读预览</span></div><div class="code-block"><div class="code-caption"><span>${esc(files[t.file].name)}</span><span>示例文件</span></div><pre>${esc(files[t.file].content)}</pre></div><p class="lede">文件内容用于布局评审，不是当前源文件的实时视图。</p></article>`;
  return `<div class="empty-conversation"><span class="empty-mark">π</span><h2>从一个想法开始</h2><p>描述你要完成的工作。这里的输入只在本地原型中模拟，不会发送给模型。</p></div>`;
}
function renderPane(p) {
  const t=tab(p);renderTabs(p);
  $(`#caption-${p}`).innerHTML=icon(t.kind==='file'?'file':'branch')+`<span>${t.kind==='file'?'工作区文件':p===0?'主会话 · 组件与界面':'并行会话 · 运行与验证'}</span>`;
  const container=$(`#messages-${p}`);
  container.innerHTML=(t.messages.length&&t.kind==='empty'?'':fixture(t))+t.messages.map(m=>m.role==='user'?userMessage(m.text,'刚刚'):assistant(`<p>${esc(m.text).replace(/\n/g,'<br>')}</p>`,'刚刚')).join('');
  $$('details',container).forEach(e=>e.open=t.openDetails.includes(e.dataset.detail));
  container.scrollTop=t.scroll;
  $(`#draft-${p}`).value=t.draft;
  $(`[data-model="${p}"]`).value=t.model;
  $(`[data-thinking="${p}"]`).value=t.thinking;
  renderComposer(p); renderMobileTabs();
}
function renderComposer(p) {
  const t=tab(p);
  $(`#execution-${p}`).innerHTML=t.running?`<span class="spinner"></span><span>正在整理组件 <span>· 模拟运行</span></span><span class="execution-time">02:47</span>`:`${icon(t.result==='stopped'?'stop':'check')}<span>${t.result==='stopped'?'模拟任务已停止':t.kind==='empty'?'准备就绪':t.kind==='file'?'文件只读预览':'本轮已完成 · 示例'}</span>${t.queue.length?`<span class="execution-time">${t.queue.length} 条待发送</span>`:''}`;
  $(`#execution-${p}`).hidden=currentDesign==='quiet'&&!t.running&&t.result!=='stopped'&&!t.queue.length;
  $(`[data-stop="${p}"]`).hidden=!t.running;
  $(`[data-composer="${p}"] .send-button`).disabled=!t.draft.trim()&&!t.attachments.length&&!(t.queue.length&&!t.running);
  $(`[data-composer="${p}"] .send-button`).title=t.running?'加入消息队列 · ⌘ Enter':t.queue.length&&!t.draft.trim()?'发送排队消息':'发送 · ⌘ Enter';
  $(`#attachments-${p}`).innerHTML=t.attachments.map((a,i)=>`<span class="attachment-chip"><span>${esc(a)}</span><button type="button" data-remove-attachment="${i}" data-group="${p}" aria-label="移除附件 ${esc(a)}">×</button></span>`).join('');
  $(`#queue-${p}`).innerHTML=t.queue.map((q,i)=>`<div class="queued-message">${icon('clock')}<span>待发送 · ${esc(q.text)}</span><button type="button" data-remove-queue="${i}" data-group="${p}" aria-label="移除排队消息">×</button></div>`).join('');
}
function renderMobileTabs() {
  $$('[data-mobile-pane]').forEach(b=>{const p=Number(b.dataset.mobilePane);b.textContent=`会话${p===0?'一':'二'} · ${tab(p).label}`;b.setAttribute('aria-pressed',String(activePane===p));});
  $$('[data-pane]').forEach(el=>el.classList.toggle('is-visible',Number(el.dataset.pane)===activePane));
}
function send(p) {
  const t=tab(p);savePane(p);
  let text=t.draft.trim();
  const att=t.attachments.length?`\n[附件：${t.attachments.join('、')}]`:'';
  if(!text&&!att&&!t.queue.length)return;
  if(t.running){if(!text&&!att)return;t.queue.push({text:text+att});t.draft='';t.attachments=[];renderPane(p);announce('消息已加入本地模拟队列');$(`#draft-${p}`).focus();return;}
  const outgoing=t.queue.splice(0);if(text||att)outgoing.push({text:text+att});
  outgoing.forEach(q=>t.messages.push({role:'user',text:q.text}));
  t.messages.push({role:'assistant',text:'已收到。（预览模拟）这里展示消息发送后的排版与反馈；没有调用模型或修改项目文件。'});
  t.draft='';t.attachments=[];t.result='complete';renderPane(p);
  $(`#messages-${p}`).scrollTop=$(`#messages-${p}`).scrollHeight;
  $(`#draft-${p}`).focus();announce('已生成本地预览回复');
}
function newSession(p,label='新会话',kind='empty',file=null) {
  savePane(p);const id=`new-${++sessionSerial}`;const t=makeTab(id,label,kind);t.file=file;
  ws().groups[p].tabs.push(t);ws().groups[p].active=id;activePane=p;renderPane(p);renderInspector();
  $(`#draft-${p}`).focus();$(`#tabs-${p} [aria-selected="true"]`).scrollIntoView({block:'nearest',inline:'nearest'});
}
function closeSession(p,id) {
  savePane(p);const g=ws().groups[p],index=g.tabs.findIndex(t=>t.id===id);
  if(index<0)return;g.tabs.splice(index,1);
  if(!g.tabs.length){const t=makeTab(`new-${++sessionSerial}`,'新会话','empty');g.tabs.push(t);}
  if(g.active===id)g.active=g.tabs[Math.min(index,g.tabs.length-1)].id;
  renderPane(p);renderInspector();$(`#tabs-${p} [aria-selected="true"]`).focus();
}

const agents=[
  {id:'audit',name:'统一按钮与交互状态',role:'界面整理',state:'running',time:'02:47',source:'UI 整理',session:'ui',description:'检查页面中的独立样式，让按钮共享尺寸、图标与交互状态。'},
  {id:'recovery',name:'修复恢复扫描告警',role:'代码修复',state:'complete',time:'01:28',source:'pi-crew 适配',session:'crew',description:'跳过可重试的锁竞争，保留真正异常的告警，并核对终态过滤。'},
  {id:'verification',name:'验证组件回归',role:'独立验证',state:'pending',time:'待开始',source:'UI 整理',session:'ui',description:'等待界面整理任务完成后，检查焦点、控件尺寸与强调色。'},
];
const files={
  controls:{name:'controls.rs',path:'crates/ui-component/src/controls.rs',content:'// 示例：共享控件样式\npub fn toolbar_button(id: ElementId) -> Button {\n    Button::new(id)\n        .small()\n        .outline()\n}\n\n// 颜色从语义主题统一读取'},
  appearance:{name:'appearance.rs',path:'crates/ui-settings/src/view/appearance.rs',content:'// 示例：外观偏好\nAppearance {\n    theme: ThemeMode::System,\n    accent: AccentColor::Blue,\n    density: Density::Standard,\n}'},
  readme:{name:'README.md',path:'README.md',content:'# MiniPi\n\n一个围绕项目与会话组织的桌面工作空间。\n\n- 项目与工作区\n- 独立会话与分栏\n- 文件与子代理\n\n这是设计预览中的示例文件。'},
  design:{name:'DESIGN.md',path:'DESIGN.md',content:'# 工作台设计研究\n\n01 Graphite / 精密工作台\n02 Paper / 编辑室\n03 Studio / 分层画布\n04 Quiet / 清晰对话\n\n保留功能关系，重新设计视觉层级。'},
};
function visibleAgents() {
  if(currentWorkspace!=='self')return [];
  const live=agents.map(a=>({...a,state:a.id==='audit'&&!ws().groups.some(g=>g.tabs.some(t=>t.id==='ui'&&t.running))?'stopped':a.state}));
  return inspectorScope==='all'?live:live.filter(a=>a.session===tab(activePane).id);
}
function renderInspector() {
  $('.tiny-count').textContent=visibleAgents().length;
  $$('[data-inspector]').forEach(b=>{const selected=b.dataset.inspector===inspectorTab;b.setAttribute('aria-selected',String(selected));b.tabIndex=selected?0:-1;});
  $('#inspector-body').setAttribute('aria-labelledby',`inspector-${inspectorTab}`);
  if(inspectorTab==='files') { renderFiles();return; }
  const list=visibleAgents();
  const current=list.find(a=>a.id===selectedAgent)||list[0];
  if(current)selectedAgent=current.id;
  $('#inspector-body').innerHTML=`<div class="inspector-scope"><select id="agent-scope" aria-label="子代理会话范围"><option value="all" ${inspectorScope==='all'?'selected':''}>全部对话</option><option value="current" ${inspectorScope==='current'?'selected':''}>当前对话</option></select></div><div class="inspector-section-label"><span>任务</span><span>${list.length} 个</span></div>`+(list.length?`<div class="agent-list">${list.map(a=>`<button class="agent-row" data-agent="${a.id}" aria-pressed="${a.id===selectedAgent}"><span class="agent-avatar">${icon('agent')}</span><span class="agent-text"><strong>${a.name}</strong><span class="agent-meta">${a.state==='running'?'<span class="spinner"></span>':a.state==='complete'?icon('check'):icon('clock')}<span>${({running:'运行中',complete:'已完成',pending:'等待中',stopped:'已停止'})[a.state]}</span><time>${a.time}</time></span></span></button>`).join('')}</div><section class="agent-detail"><div class="inspector-section-label">任务详情</div><h3>${current.name}</h3><p>${current.description}</p><dl class="detail-pairs"><div><dt>角色</dt><dd>${current.role}</dd></div><div><dt>来自</dt><dd>${current.source}</dd></div><div><dt>模型</dt><dd>GPT-6.1 Sol</dd></div></dl><ul class="task-steps"><li>${current.state==='pending'?'<span class="step-pending"></span>':icon('check')}读取任务上下文</li><li>${current.state==='running'?'<span class="spinner"></span>':current.state==='complete'?icon('check'):'<span class="step-pending"></span>'}实施与核对</li><li>${current.state==='complete'?icon('check'):'<span class="step-pending"></span>'}返回验证结果</li></ul><button class="quiet-button open-child" data-open-child="${current.id}">查看子会话 ${icon('arrow')}</button></section>`:`<div class="inspector-empty">${icon('agent')}<strong>这里还没有子代理</strong><p>当前对话的子代理任务会显示在这里。</p><button class="quiet-button" id="show-all-agents">查看全部对话</button></div>`);
}
function fileButton(key,modified=false) { const f=files[key];return `<button class="file-button" data-file="${key}" aria-pressed="${selectedFile===key}">${icon('file')}<span>${f.name}</span>${modified?'<span class="modified">M</span>':''}</button>`; }
function renderFiles() {
  $('#inspector-body').innerHTML=`<div class="inspector-section-label"><span>${esc(projectForWorkspace(currentWorkspace).name)}</span><span>示例文件</span></div><div class="file-tree"><details open><summary>${icon('chevron')}${icon('folder')} crates</summary><div class="tree-children"><details open><summary>${icon('folder')} ui-component</summary><div class="tree-children">${fileButton('controls',true)}</div></details><details open><summary>${icon('folder')} ui-settings</summary><div class="tree-children">${fileButton('appearance',true)}</div></details></div></details>${fileButton('readme')}${fileButton('design')}</div>`;
}
function toggleInspector(force) {
  const el=$('#inspector');const visible=getComputedStyle(el).display!=='none';const open=force??!visible;
  app.classList.toggle('inspector-hidden',!open);el.classList.toggle('force-open',open);
  $('#toggle-inspector').setAttribute('aria-expanded',String(open));$('#toggle-inspector').setAttribute('aria-label',open?'隐藏辅助面板':'显示辅助面板');
  if(!open)$('#toggle-inspector').focus();
}
function toggleNav(force) {
  const el=$('#navigation');const open=force??getComputedStyle(el).display==='none';
  app.classList.toggle('nav-hidden',!open);el.classList.toggle('force-open',open);
  $('#toggle-nav').setAttribute('aria-expanded',String(open));$('#toggle-nav').setAttribute('aria-label',open?'隐藏项目导航':'显示项目导航');
}
function openModal(title,body,footer='',commit=null,eyebrow='MiniPi') {
  modalTrigger=document.activeElement;modalCommit=commit;
  $('#modal-title').textContent=title;$('#modal-eyebrow').textContent=eyebrow;
  $('#modal-body').innerHTML=body;$('#modal-footer').innerHTML=footer;
  modal.showModal();const input=$('input:not([type="color"])',modal);if(input)input.focus();
}
function formDialog(title,label,placeholder,commit) {
  openModal(title,`<label class="field-label" for="dialog-name">${label}</label><input id="dialog-name" type="text" maxlength="40" placeholder="${placeholder}" required autocomplete="off">`,'<button class="secondary-button" type="button" data-dismiss>取消</button><button class="primary-button" type="submit">创建</button>',()=>{const v=$('#dialog-name').value.trim();if(!v)return false;commit(v);});
}
function newProject() { formDialog('新建项目','项目名称','例如：my-project',name=>{const id=`project-${++sessionSerial}`;projects.push({id,name,expanded:true,workspaces:[{id:`${id}-default`,name:'Default'}]});activateWorkspace(`${id}-default`);}); }
function newWorkspace(projectId) { formDialog('新建工作区','工作区名称','例如：界面探索',name=>{const id=`workspace-${++sessionSerial}`;const p=projects.find(p=>p.id===projectId);p.expanded=true;p.workspaces.push({id,name});activateWorkspace(id);}); }
function activateWorkspace(id) {
  savePane(0);savePane(1);currentWorkspace=id;
  if(!workspaces.has(id))workspaces.set(id,{groups:[{active:'welcome',tabs:[makeTab('welcome','新会话','empty')]},{active:'parallel',tabs:[makeTab('parallel','并行会话','empty')]}]});
  renderNavigation();renderPane(0);renderPane(1);renderInspector();
  if(innerWidth<=640)toggleNav(false);
}
function openSearch() {
  openModal('快速找到会话','<label class="sr-only" for="session-search">搜索会话</label><input type="search" id="session-search" placeholder="输入会话名称…" autocomplete="off"><div class="search-results" id="search-results"></div>');
  renderSearch('');$('#session-search').addEventListener('input',e=>renderSearch(e.target.value));
}
function renderSearch(query) { const all=ws().groups.flatMap((g,p)=>g.tabs.map(t=>({...t,p}))).filter(t=>t.label.toLowerCase().includes(query.toLowerCase()));$('#search-results').innerHTML=all.length?all.map(t=>`<button type="button" class="search-result" data-search-session="${t.id}" data-group="${t.p}">${icon('chat')}<span>${esc(t.label)}</span><small>会话${t.p===0?'一':'二'}</small></button>`).join(''):'<p>没有匹配的会话，试试其他名称。</p>'; }
function showNotes() { const d=designInfo[currentDesign];openModal(`${d.name} · ${d.title}`,`<p>${d.description}</p><dl class="design-spec"><dt>表面</dt><dd>${d.surface}</dd><dt>字体</dt><dd>${d.type}</dd><dt>空间</dt><dd>${d.space}</dd><dt>适合</dt><dd>${d.fit}</dd></dl><p class="dialog-footnote">四版共享相同的功能骨架与当前会话状态。切换强调色不会改动成功、失败等状态色。所有会话、代码、任务与测试结果均为示例；刷新页面会重置交互。</p>`,'',null,'设计研究 / '+({graphite:'01',paper:'02',studio:'03',quiet:'04'})[currentDesign]); }
function showSettings() { openModal('外观设置',`<label class="field-label" for="settings-design">工作台设计</label><select id="settings-design">${Object.entries(designInfo).map(([k,d])=>`<option value="${k}" ${currentDesign===k?'selected':''}>${d.name} · ${d.title}</option>`).join('')}</select><label class="field-label" for="settings-accent">强调色</label><input id="settings-accent" type="color" value="${accent}" aria-label="设置强调色"><p class="dialog-footnote">设置立即应用于预览。此处只影响 HTML 原型，不会修改 MiniPi 的真实外观偏好。</p>`);$('#settings-design').addEventListener('change',e=>setDesign(e.target.value));$('#settings-accent').addEventListener('input',e=>setAccent(e.target.value)); }
async function copyText(text) {
  try { await navigator.clipboard.writeText(text);toast('已复制回复'); }
  catch { const area=document.createElement('textarea');area.value=text;area.style.position='fixed';area.style.opacity='0';document.body.append(area);area.select();const ok=document.execCommand('copy');area.remove();toast(ok?'已复制回复':'浏览器未允许复制，请选中文字复制'); }
}

document.addEventListener('click',e=>{
  const b=e.target.closest('button');if(!b)return;
  if(b.dataset.designChoice)setDesign(b.dataset.designChoice);
  if(b.dataset.accent)setAccent(b.dataset.accent);
  if(b.dataset.project){const p=projects.find(p=>p.id===b.dataset.project);p.expanded=!p.expanded;renderNavigation();}
  if(b.dataset.workspace)activateWorkspace(b.dataset.workspace);
  if(b.dataset.newWorkspace)newWorkspace(b.dataset.newWorkspace);
  if(b.dataset.newPane!==undefined)newSession(Number(b.dataset.newPane));
  if(b.dataset.session)selectTab(Number(b.dataset.group),b.dataset.session);
  if(b.dataset.closeSession)closeSession(Number(b.dataset.group),b.dataset.closeSession);
  if(b.dataset.mobilePane!==undefined){activePane=Number(b.dataset.mobilePane);renderMobileTabs();if(inspectorScope==='current')renderInspector();}
  if(b.dataset.inspector){inspectorTab=b.dataset.inspector;renderInspector();$(`[data-inspector="${inspectorTab}"]`).focus();}
  if(b.dataset.agent){selectedAgent=b.dataset.agent;renderInspector();$(`[data-agent="${selectedAgent}"]`).focus();}
  if(b.dataset.file){
    selectedFile=b.dataset.file;
    const p=activePane,opened=ws().groups[p].tabs.find(t=>t.kind==='file'&&t.file===selectedFile);
    if(opened){selectTab(p,opened.id);renderFiles();}
    else newSession(p,files[selectedFile].name,'file',selectedFile);
    if(innerWidth<1280)toggleInspector(false);
    $(`#tabs-${p} [aria-selected="true"]`).focus();
  }
  if(b.dataset.openChild){const a=agents.find(a=>a.id===b.dataset.openChild);newSession(1,a.name,'child');if(innerWidth<1280)toggleInspector(false);}
  if(b.dataset.stop!==undefined){const p=Number(b.dataset.stop);savePane(p);tab(p).running=false;tab(p).result='stopped';renderPane(p);renderInspector();$(`#draft-${p}`).focus();announce('模拟任务已停止，排队消息已保留');}
  if(b.dataset.removeAttachment!==undefined){const p=Number(b.dataset.group);tab(p).attachments.splice(Number(b.dataset.removeAttachment),1);renderComposer(p);}
  if(b.dataset.removeQueue!==undefined){const p=Number(b.dataset.group);tab(p).queue.splice(Number(b.dataset.removeQueue),1);renderComposer(p);}
  if(b.hasAttribute('data-copy-message'))copyText($('.message-content',b.closest('.message')).innerText);
  if(b.dataset.sessionInfo!==undefined){const p=Number(b.dataset.sessionInfo),t=tab(p);openModal(t.label,`<dl class="detail-pairs"><div><dt>工作区</dt><dd>${esc(workspaceName())}</dd></div><div><dt>模型</dt><dd>${esc(t.model)}</dd></div><div><dt>思考强度</dt><dd>${esc(t.thinking)}</dd></div><div><dt>状态</dt><dd>${t.running?'模拟运行中':'就绪'}</dd></div><div><dt>排队消息</dt><dd>${t.queue.length}</dd></div></dl><p>当前会话的内容和运行状态都是本地示例。</p>`);}
  if(b.dataset.context!==undefined){const p=Number(b.dataset.context);openModal('上下文用量',`<dl class="detail-pairs"><div><dt>当前会话</dt><dd>${esc(tab(p).label)}</dd></div><div><dt>已使用</dt><dd>${p===0?'28%':'16%'}</dd></div><div><dt>模型</dt><dd>${esc(tab(p).model)}</dd></div><div><dt>思考强度</dt><dd>${esc(tab(p).thinking)}</dd></div></dl><p>用量为示例。切换会话时，模型与思考强度跟随该会话保存。</p>`);}
  if(b.dataset.searchSession){const p=Number(b.dataset.group);modal.close();selectTab(p,b.dataset.searchSession);setTimeout(()=>$(`#tabs-${p} [aria-selected="true"]`).focus(),0);}
  if(b.hasAttribute('data-dismiss'))modal.close();
  if(b.dataset.command){const c=b.dataset.command;if(c==='new-project')newProject();if(c==='search')openSearch();if(c==='settings')showSettings();if(c==='navigation')toggleNav(true);if(c==='new-session')newSession(activePane);if(c==='files'||c==='agents'){inspectorTab=c;renderInspector();toggleInspector(true);}}
  if(b.id==='show-all-agents'){inspectorScope='all';renderInspector();}
});
$('#accent-picker').addEventListener('input',e=>setAccent(e.target.value));
$('#quiet-appearance').addEventListener('click',()=>setAppearance(appearance==='dark'?'light':'dark'));
$('#toggle-nav').addEventListener('click',()=>toggleNav());
$('#toggle-inspector').addEventListener('click',()=>toggleInspector());
$('#close-inspector').addEventListener('click',()=>toggleInspector(false));
$('#toggle-split').addEventListener('click',()=>{app.classList.toggle('single-pane');syncPaneMode();renderMobileTabs();});
$('#design-notes').addEventListener('click',showNotes);
$('#focus-preview').addEventListener('click',()=>{$('.preview-bar').hidden=true;$('#restore-preview').hidden=false;$('#restore-preview').focus();});
$('#restore-preview').addEventListener('click',()=>{$('.preview-bar').hidden=false;$('#restore-preview').hidden=true;$('#focus-preview').focus();});
$('#close-modal').addEventListener('click',()=>modal.close());
modal.addEventListener('close',()=>{modalCommit=null;if(modalTrigger?.isConnected)modalTrigger.focus();});
$('#dialog-form').addEventListener('submit',e=>{if(modalCommit){e.preventDefault();if(modalCommit()!==false)modal.close();}});
$('#inspector-body').addEventListener('change',e=>{if(e.target.id==='agent-scope'){inspectorScope=e.target.value;renderInspector();$('#agent-scope').focus();}});
for(let p=0;p<2;p++) {
  $(`[data-composer="${p}"]`).addEventListener('submit',e=>{e.preventDefault();send(p);});
  $(`#draft-${p}`).addEventListener('input',e=>{tab(p).draft=e.target.value;renderComposer(p);});
  $(`#draft-${p}`).addEventListener('keydown',e=>{if(e.key==='Enter'&&(e.metaKey||e.ctrlKey)&&!e.isComposing){e.preventDefault();send(p);}});
  $(`[data-pane="${p}"]`).addEventListener('focusin',()=>{const changed=activePane!==p;activePane=p;renderMobileTabs();if(changed&&inspectorScope==='current')renderInspector();});
  $(`[data-model="${p}"]`).addEventListener('change',e=>tab(p).model=e.target.value);
  $(`[data-thinking="${p}"]`).addEventListener('change',e=>tab(p).thinking=e.target.value);
  $(`[data-file-input="${p}"]`).addEventListener('change',e=>{tab(p).attachments.push(...[...e.target.files].map(f=>f.name));e.target.value='';renderComposer(p);});
}
document.addEventListener('keydown',e=>{
  if((e.metaKey||e.ctrlKey)&&e.key.toLowerCase()==='k'){e.preventDefault();if(!modal.open)openSearch();}
  if(e.key==='Escape'&&!modal.open){if(innerWidth<1280&&$('#inspector').classList.contains('force-open'))toggleInspector(false);else if(innerWidth<=640&&$('#navigation').classList.contains('force-open')){toggleNav(false);$('#toggle-nav').focus();}}
  if(e.target.matches('.session-tab')&&['ArrowLeft','ArrowRight','Home','End'].includes(e.key)){e.preventDefault();const p=Number(e.target.dataset.group),g=ws().groups[p],i=g.tabs.findIndex(t=>t.id===g.active);const next=e.key==='Home'?0:e.key==='End'?g.tabs.length-1:(i+(e.key==='ArrowRight'?1:-1)+g.tabs.length)%g.tabs.length;selectTab(p,g.tabs[next].id);$(`#tabs-${p} [aria-selected="true"]`).focus();}
  if(e.target.matches('[data-inspector]')&&['ArrowLeft','ArrowRight','Home','End'].includes(e.key)){e.preventDefault();inspectorTab=e.key==='Home'?'files':e.key==='End'?'agents':inspectorTab==='files'?'agents':'files';renderInspector();$(`[data-inspector="${inspectorTab}"]`).focus();}
});
const resizer=$('#pane-resizer');
function setSplit(value) {
  const width=$('#pane-layout').clientWidth-resizer.getBoundingClientRect().width;
  const min=currentDesign==='quiet'?Math.max(35,Math.min(50,448/Math.max(1,width)*100)):35;
  const v=Math.min(100-min,Math.max(min,value));
  $('#pane-layout').style.setProperty('--split',v);
  resizer.setAttribute('aria-valuenow',String(Math.round(v)));
  resizer.setAttribute('aria-valuemin',String(Math.ceil(min)));
  resizer.setAttribute('aria-valuemax',String(Math.floor(100-min)));
}
resizer.addEventListener('pointerdown',e=>{resizer.setPointerCapture(e.pointerId);resizer.dataset.dragging='true';});
resizer.addEventListener('pointermove',e=>{if(resizer.dataset.dragging!=='true')return;const r=$('#pane-layout').getBoundingClientRect();setSplit((e.clientX-r.left)/r.width*100);});
for(const name of ['pointerup','pointercancel','lostpointercapture'])resizer.addEventListener(name,()=>delete resizer.dataset.dragging);
resizer.addEventListener('keydown',e=>{if(['ArrowLeft','ArrowRight','Home'].includes(e.key)){e.preventDefault();setSplit(e.key==='Home'?50:Number(resizer.getAttribute('aria-valuenow'))+(e.key==='ArrowRight'?2:-2));}});
window.addEventListener('message',e=>{if(e.source===parent&&e.data?.type==='minipi-accent')setAccent(e.data.value);});
function syncPaneMode() {
  const auto=innerWidth<1000||(currentDesign==='quiet'&&$('.workspace').clientWidth<897);
  app.classList.toggle('auto-single',auto);
  const split=!auto&&!app.classList.contains('single-pane');
  $('#toggle-split').disabled=auto;
  $('#toggle-split').setAttribute('aria-pressed',String(split));
  $('#toggle-split').setAttribute('aria-label',auto?'会话区较窄，自动使用单栏':split?'切换为单栏会话':'切换为双栏会话');
  $('#toggle-split').title=auto?'加宽会话区，或收起侧栏以使用双栏':'单栏 / 双栏';
  if(!auto)setSplit(Number(resizer.getAttribute('aria-valuenow'))||50);
}
function syncResponsiveControls() { $('#toggle-nav').setAttribute('aria-expanded',String(getComputedStyle($('#navigation')).display!=='none'));$('#toggle-inspector').setAttribute('aria-expanded',String(getComputedStyle($('#inspector')).display!=='none'));syncPaneMode(); }
window.addEventListener('resize',syncResponsiveControls);
hydrateIcons();renderNavigation();renderPane(0);renderPane(1);renderInspector();
const params=new URLSearchParams(location.search);
setAppearance(['light','dark'].includes(params.get('appearance'))?params.get('appearance'):matchMedia('(prefers-color-scheme: dark)').matches?'dark':'light');
setDesign(designInfo[params.get('design')]?params.get('design'):'quiet');
if(params.has('accent'))setAccent(params.get('accent'));
if(params.get('embed')==='1'){$('.preview-bar').hidden=true;$('#restore-preview').hidden=false;}
syncResponsiveControls();
if(typeof ResizeObserver!=='undefined')new ResizeObserver(syncPaneMode).observe($('.workspace'));
