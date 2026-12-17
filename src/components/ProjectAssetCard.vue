<script lang="ts">
export type CardSection = "overview" | "logs" | "git" | "changes" | "history" | "pull" | "commit" | "push";
</script>

<script setup lang="ts">
import { computed } from "vue";
import type { RepositoryAsset, RunningProjectProcess } from "../services/backend";
import { publicError } from "../utils/feedback";
import NavIcon from "./NavIcon.vue";

const props = defineProps<{
  asset: RepositoryAsset;
  description: string;
  runtime?: RunningProjectProcess;
  status: string;
  statusLabel: string;
  duration: string;
  now: number;
  startingPath: string;
  openingPath: string;
  pinSaving: boolean;
}>();
const emit = defineEmits<{
  open: [section: CardSection];
  pin: [];
  category: [];
  branch: [event: MouseEvent];
  url: [];
  run: [];
  editor: [];
}>();

const symbol = computed(() => {
  const kind = [props.asset.category, props.asset.technologyStack, props.asset.name].join(" ");
  if (/移动|小程序|uni-app|android|ios\b|mobile/i.test(kind)) return "mobile";
  if (/大屏|可视化|图表|数据分析/.test(kind)) return "chart";
  if (/后端|服务|spring|java\b|rust|server/i.test(kind)) return "service";
  return "project";
});
const commitTime = computed(() => {
  const date = new Date(props.asset.lastCommitAt);
  if (!Number.isFinite(date.getTime())) return "";
  const minutes = Math.floor((props.now - date.getTime()) / 60000);
  if (minutes < 0 || minutes >= 1440) return date.toLocaleDateString("zh-CN");
  if (minutes < 1) return "刚刚";
  return minutes < 60 ? `${minutes} 分钟前` : `${Math.floor(minutes / 60)} 小时前`;
});
const lastCommit = computed(() => publicError(props.asset.lastCommitSubject || (props.asset.commitCount ? "查看提交历史" : "暂无提交记录")));
const runHint = computed(() => {
  if (props.status === "failed") return publicError(props.runtime?.errorMessage || props.asset.runtimeError || "运行异常");
  if (props.runtime) return "正在获取运行地址…";
  return publicError(props.asset.startCommand || "首次启动时自动识别");
});
const launchLabel = computed(() => {
  if (props.startingPath === props.asset.path) return props.runtime ? "停止中…" : "启动中…";
  if (props.runtime) return "停止";
  return props.status === "failed" ? "重启" : "启动";
});
</script>

<template>
  <article class="panel project-card" :aria-label="asset.name">
    <div class="body">
      <div class="identity line">
        <div class="symbol" :class="symbol">
          <svg viewBox="0 0 24 24" aria-hidden="true">
            <path v-if="symbol === 'mobile'" d="M7 2h10a2 2 0 0 1 2 2v16a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2M10 5h4M11 19h2"/>
            <path v-else-if="symbol === 'chart'" d="M4 3h16a2 2 0 0 1 2 2v11a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2M8 22h8M12 18v4M7 14v-3M12 14V7M17 14V9"/>
            <path v-else-if="symbol === 'service'" d="m12 2 10 5.5v9L12 22 2 16.5v-9zM2 7.5 12 13l10-5.5M12 13v9M7 5l10 5.5"/>
            <path v-else d="M12 2 2 7l10 5 10-5zM2 12l10 5 10-5M2 17l10 5 10-5"/>
          </svg>
        </div>
        <button class="project-name fill" :title="asset.name + ' · ' + asset.path" @click="emit('open', 'overview')">
          <strong class="cut">{{ asset.name }}</strong><span class="path cut">{{ asset.path }}</span>
        </button>
        <span class="status" :class="status">{{ statusLabel }}</span>
        <button class="icon-button star" :disabled="pinSaving" :aria-label="'取消置顶 ' + asset.name" title="取消置顶" @click="emit('pin')">★</button>
      </div>

      <div class="meta line">
        <button class="category cut" :title="'修改分类 · ' + asset.category" @click="emit('category')">{{ asset.category || "待确认" }} ⌄</button>
        <span class="fill cut" :title="description">{{ description }}</span>
        <span v-if="asset.technologyStack" class="stack cut" :title="asset.technologyStack">{{ asset.technologyStack }}</span>
      </div>
      <div class="runtime line">
        <button v-if="runtime?.localUrl" class="address cut" :title="'打开 ' + publicError(runtime.localUrl)" @click="emit('url')">
          ↗ {{ publicError(runtime.localUrl).replace(/^https?:\/\//, "") }}
        </button>
        <button v-else class="command cut" :class="{ failed: status === 'failed' }" :title="runHint" @click="emit('open','logs')">
          {{ status === 'failed' ? '⚠' : '›_' }} {{ runHint }}
        </button>
        <button class="runtime-detail" @click="emit('open','logs')">
          {{ status === 'failed' ? "查看日志 ›" : runtime ? "已运行 " + duration : "启动命令" }}
        </button>
      </div>

      <div class="branch-line line">
        <button class="branch line" :title="'切换分支 · ' + (asset.defaultBranch || '无分支')" aria-haspopup="dialog" @click="emit('branch', $event)">
          <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M6 3v12m0 0a3 3 0 1 0 0 6 3 3 0 1 0 0-6M18 3a3 3 0 1 0 0 6 3 3 0 1 0 0-6M18 9c0 7-7 5-9 8"/></svg>
          <span class="cut">{{ asset.defaultBranch || "无分支" }}</span>
          <svg viewBox="0 0 24 24" aria-hidden="true"><path d="m6 9 6 6 6-6"/></svg>
        </button>
        <button class="sync" :title="`领先 ${asset.aheadCount} 个提交，落后 ${asset.behindCount} 个提交（上次更新）`" @click="emit('open','git')">
          <span :class="{ clean: asset.aheadCount }">↑{{ asset.aheadCount }}</span>
          <span :class="{ dirty: asset.behindCount }">↓{{ asset.behindCount }}</span>
        </button>
        <button v-if="asset.healthLevel === '失败'" class="failed health cut" :title="publicError(asset.healthSummary)" @click="emit('open','overview')">仓库异常</button>
        <button class="changes cut" :class="asset.hasUncommittedChanges || asset.changedFileCount ? 'dirty' : 'clean'" @click="emit('open','changes')">
          {{ asset.changedFileCount ? asset.changedFileCount + " 个文件修改" : asset.hasUncommittedChanges ? "有未提交修改" : "工作区干净" }}
        </button>
      </div>
      <button class="latest line" :title="[lastCommit, asset.lastCommitAt].filter(Boolean).join(' · ')" @click="emit('open','history')">
        <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M2 12h5M17 12h5M17 12a5 5 0 1 1-10 0 5 5 0 1 1 10 0"/></svg>
        <span class="fill cut">{{ lastCommit }}</span><time v-if="commitTime" :datetime="asset.lastCommitAt">{{ commitTime }}</time>
      </button>
    </div>
    <footer class="line actions">
      <button class="button small launch" :class="runtime ? 'danger-button' : 'primary'" :disabled="!!startingPath" @click="emit('run')">
        <span v-if="startingPath !== asset.path" aria-hidden="true">{{ runtime ? '■' : '▶' }}</span>{{ launchLabel }}
      </button>
      <button class="button small secondary editor" :disabled="!!openingPath" title="使用 VS Code 打开项目" @click="emit('editor')">
        <NavIcon name="projects"/>{{ openingPath === asset.path ? "打开中…" : "打开项目" }}
      </button>
      <div class="line tools">
        <button class="button small pull" :class="{ dirty: asset.behindCount }" title="核对并拉取远端更新" @click="emit('open','pull')">
          <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 3v16M5 12l7 7 7-7"/></svg>拉取
        </button>
        <button class="button small commit" :class="{ hot: asset.hasUncommittedChanges }" title="查看修改和提交范围" @click="emit('open','commit')">
          <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M2 12h5M17 12h5M17 12a5 5 0 1 1-10 0 5 5 0 1 1 10 0"/></svg>提交
        </button>
        <button class="button small push" :class="{ hot: asset.aheadCount }" title="核对并推送本地提交" @click="emit('open','push')">
          <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 21V5M5 12l7-7 7 7"/></svg>推送
        </button>
        <button class="button small git" title="全部 Git 操作" @click="emit('open','git')">Git ›</button>
      </div>
    </footer>
  </article>
</template>

<style scoped>
.project-card {
  display:flex; flex-direction:column; min-width:0; container-type:inline-size;
  border-radius:13px; box-shadow:none; font-size:12px;
}
.project-card:hover { border-color:color-mix(in srgb,var(--primary) 42%,var(--line)); }
.body { padding:17px 17px 13px; flex:1; }
.line { display:flex; align-items:center; gap:9px; min-width:0; }
.fill { flex:1; min-width:0; text-align:left; }
.cut { display:block; min-width:0; overflow:hidden; white-space:nowrap; text-overflow:ellipsis; }
svg { width:16px; height:16px; fill:none; stroke:currentColor; stroke-width:1.7; stroke-linecap:round; stroke-linejoin:round; flex:none; }
.body button { padding:0; border:0; background:transparent; border-radius:6px; }
.body button:hover { background:var(--surface-2); }
.symbol { display:grid; place-items:center; width:40px; height:40px; border-radius:11px; color:var(--primary); background:color-mix(in srgb,currentColor 13%,var(--surface)); }
.symbol svg { width:23px; height:23px; }
.mobile,.running,.address,.clean { color:var(--success); }
.chart,.dirty,.starting,.star { color:var(--warning); }
.service { color:light-dark(#246895,#7abbff); }
.failed { color:var(--danger); }
.project-name strong { font-size:17px; }
.path { margin-top:4px; font-family:Consolas,monospace; color:var(--muted); }
.status { display:flex; align-items:center; gap:6px; padding:4px 9px; border-radius:20px; white-space:nowrap; background:color-mix(in srgb,currentColor 10%,var(--surface)); }
.status::before { content:""; width:6px; height:6px; border-radius:50%; background:currentColor; }
.idle,.stopped,.meta,.runtime,.latest,.sync { color:var(--muted); }
.star { font-size:18px; width:29px; }
.meta { margin:12px 0 9px; }
.body .category { color:var(--text); max-width:32%; padding:4px 7px; background:var(--surface-2); font-size:11px; }
.stack { max-width:39%; }
.runtime { height:32px; justify-content:space-between; }
.runtime button,.latest { height:26px; }
.command,.address { font-family:Consolas,"Microsoft YaHei",monospace; text-align:left; }
.branch-line { border-top:1px solid var(--line); padding:12px 0 9px; margin-top:8px; }
.body .branch { padding:5px 7px; background:var(--primary-soft); color:var(--primary); gap:4px; max-width:54%; font:600 12px Consolas,monospace; }
.branch svg { width:14px; height:14px; }
.sync { margin-left:auto; display:flex; gap:6px; font-variant-numeric:tabular-nums; }
.changes,.health { flex-shrink:0; }
.latest { width:100%; }
.actions { flex-wrap:wrap; padding:12px 15px; gap:6px; border-top:1px solid var(--line); border-radius:0 0 13px 13px; background:color-mix(in srgb,var(--surface) 60%,var(--bg)); }
.actions .button { padding:0 10px; gap:5px; font-size:12px; height:32px; }
.tools { margin-left:auto; gap:2px; }
.tools .button { background:transparent; border:0; padding:0 7px; gap:4px; font-weight:500; }
.tools .git { background:var(--surface-2); padding:0 10px; margin-left:3px; font-weight:700; }
.tools .hot,.tools .button:hover { color:var(--primary); font-weight:700; }
.tools .button:hover { background:var(--primary-soft); }
@container (max-width:490px) {
  .body { padding:13px 13px 10px; }
  .actions { padding:10px 12px; gap:5px; }
  .actions .button { padding:0 8px; }
  .tools .button { padding:0 6px; }
  .tools svg { display:none; }
  .project-name strong { font-size:16px; }
  .branch-line { gap:6px; }
}
@container (max-width:400px) {
  .editor .nav-icon { display:none; }
  .symbol { height:33px; width:33px; }
  .tools .button { padding:0 5px; }
  .identity { gap:6px; }
}
@container (max-width:350px) {
  .actions>.button,.tools .button { flex:1; }
  .tools { width:100%; }
  .symbol { display:none; }
  .branch-line { flex-wrap:wrap; }
}
@media (max-height:800px) {
  .body { padding-block:12px 8px; }
  .meta { margin:8px 0 4px; }
  .branch-line { padding:8px 0 5px; margin-top:4px; }
  .actions { padding-block:9px; }
}
</style>
