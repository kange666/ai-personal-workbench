<script setup lang="ts">
import { computed, onBeforeUnmount, ref, watch } from "vue";
import { useRouter } from "vue-router";
import {
  generateReport, getProjectOverview, isTauriRuntime,
  type ProjectOverview, type RepositoryAsset, type RepositoryAssetDetails,
} from "../services/backend";

const props = defineProps<{
  asset: RepositoryAsset;
  details: RepositoryAssetDetails;
  behind: number;
  opening: boolean;
}>();
defineEmits<{ editor: []; git: [] }>();
const router = useRouter();
const data = ref<ProjectOverview>();
const error = ref("");
const busy = ref(false);
const generating = ref("");
let sequence = 0;
const mapping = computed(() => ({ path: "/project-mapping", query: { project: props.asset.path } }));
const scope = computed(() => ({ project: data.value?.name || props.asset.name }));
const tests = computed(() => ({ path: "/testing", query: { project: props.asset.path } }));
const lastConversation = computed(() => props.details.conversations.find(item => !item.archived) || props.details.conversations[0]);
const latest = computed(() => {
  const conversation = lastConversation.value;
  const commit = props.details.commits[0];
  if (commit && (!conversation || commit.committedAt > conversation.updatedAt)) return commit.subject;
  return conversation?.title || props.asset.nextAction || "查看项目历史";
});
const pending = computed(() => {
  if (!data.value?.tapd.length) return "未关联";
  if (data.value.tapd.some(group => group.pending === null)) return "未同步";
  return data.value.tapd.reduce((sum, group) => sum + (group.pending || 0), 0);
});
const continuation = computed(() => {
  if(data.value && !data.value.ambiguous) return { path:"/work-records",query:{...scope.value,resume:"1"} };
  const conversation = lastConversation.value;
  if (conversation) return { path: "/tokens", query: { conversation: conversation.id } };
  if (data.value?.tasks.length) return { path: "/tasks", query: { task: data.value.tasks[0].id } };
  return data.value?.ambiguous ? mapping.value : { path: "/work-records", query: scope.value };
});
function duration(minutes: number | null) {
  if (minutes === null) return "待映射";
  return minutes < 60 ? minutes + " 分钟" : Math.floor(minutes / 60) + " 小时 " + minutes % 60 + " 分";
}
async function refresh() {
  const turn = ++sequence;
  const path = props.asset.path;
  busy.value = true;
  error.value = "";
  try {
    if (!isTauriRuntime()) throw new Error("请在桌面版查看项目统计。");
    const result = await getProjectOverview(path);
    if (turn === sequence) data.value = result;
  } catch (cause) {
    if (turn === sequence) error.value = String(cause);
  } finally {
    if (turn === sequence) busy.value = false;
  }
}
async function create(type: "daily" | "weekly") {
  if (!data.value || data.value.ambiguous || generating.value) return;
  const turn = sequence;
  const project = data.value.name;
  error.value = "";
  generating.value = type;
  try {
    const report = await generateReport(type, new Date().toLocaleDateString("sv-SE"), project);
    if (turn === sequence) await router.push({ path: "/reports", query: { project, report: report.id } });
  } catch (cause) {
    if (turn === sequence) error.value = String(cause);
  } finally { generating.value = ""; }
}
watch(() => props.asset.path, () => { data.value = undefined; void refresh(); }, { immediate: true });
onBeforeUnmount(() => { sequence++; });
</script>

<template>
  <section class="project-space">
    <header>
      <h3>项目工作空间 <small v-if="data && data.name !== asset.name">{{ data.name }}</small></h3>
      <div class="space-actions">
        <button class="text-button" :disabled="busy || Boolean(generating)" @click="refresh">{{ busy ? "读取中…" : "刷新概览" }}</button>
        <button class="button secondary small" :disabled="opening" @click="$emit('editor')">打开编辑器</button>
        <button class="button primary small" @click="$emit('git')">Git 提交</button>
      </div>
    </header>
    <div v-if="error" role="alert" class="scan-message error">{{ error }}</div>
    <template v-if="data">
      <div class="space-stats">
        <RouterLink :to="data.ambiguous ? mapping : { path: '/work-records', query: scope }">
          <small>今日工时 · 估算含修正</small><b>{{ duration(data.minutes) }}</b>
        </RouterLink>
        <RouterLink :to="data.ambiguous ? mapping : { path: '/tokens', query: scope }">
          <small>今日 Token</small><b>{{ data.tokens.toLocaleString('zh-CN') }}</b>
        </RouterLink>
        <RouterLink :to="data.tapd.length === 1 ? { path: '/tapd', query: { project: data.tapd[0].id } } : data.tapd.length ? '#workspace-tapd' : mapping">
          <small>待处理缺陷</small><b>{{ pending }}</b>
        </RouterLink>
        <RouterLink :to="{ path: '/api-docs', query: { projectPath: asset.path, history: data.api ? '1' : undefined } }">
          <small>七日接口变更</small>
          <b v-if="data.api" class="space-api">新增 {{ data.api.added }} · 修改 {{ data.api.updated }}<template v-if="data.api.removed"> · 移除 {{ data.api.removed }}</template></b>
          <b v-else>绑定项目</b>
        </RouterLink>
      </div>
      <nav class="space-links">
        <RouterLink :to="tests">测试中心</RouterLink>
        <RouterLink v-if="!data.ambiguous" :to="{path:'/tokens',query:scope}">项目对话</RouterLink>
        <RouterLink v-if="!data.ambiguous" :to="{path:'/work-records',query:scope}">项目历史</RouterLink>
        <RouterLink v-if="!data.ambiguous" :to="{path:'/knowledge',query:scope}">项目知识</RouterLink>
        <RouterLink :to="mapping">身份映射</RouterLink>
        <span id="workspace-tapd">
          <RouterLink v-for="group in data.tapd" :key="group.id" :to="{path:'/tapd',query:{project:group.id}}">
            TAPD · {{ group.name }} {{ group.syncFailed ? "同步异常" : "" }}
          </RouterLink>
          <RouterLink v-if="!data.tapd.length" :to="mapping">关联 TAPD</RouterLink>
        </span>
      </nav>
      <div v-if="data.ambiguous" class="space-warning">同名项目尚未区分。请在身份映射中指定不同名称，再查看汇总或生成报告。</div>
      <div class="space-issues">
        <button v-if="behind" class="text-button" @click="$emit('git')">当前分支落后 {{ behind }} 个提交</button>
        <RouterLink v-if="data.api && ['failed','error','partial','stale'].includes(data.api.status)" :to="{path:'/api-docs',query:{projectPath:asset.path,history:'1'}}">接口同步待核对</RouterLink>
        <RouterLink v-for="failure in data.failedTests.slice(0, 2)" :key="failure.id" :to="{path:'/testing',query:{project:asset.path,run:failure.id}}">测试未通过 · {{ failure.title }}</RouterLink>
        <RouterLink v-if="data.failedTests.length > 2" :to="tests">查看 {{ data.failedTests.length }} 项测试异常</RouterLink>
      </div>
      <div class="space-next">
        <div>
          <small>最近工作</small>
          <b :title="latest">{{ latest }}</b>
          <RouterLink v-for="task in data.tasks" :key="task.id" :to="{path:'/tasks',query:{task:task.id}}">待办 · {{ task.title }}</RouterLink>
        </div>
        <div class="space-actions">
          <template v-if="!data.ambiguous">
            <button class="button secondary small" :disabled="Boolean(generating) || busy" @click="create('daily')">{{ generating === 'daily' ? '生成中…' : '生成项目日报' }}</button>
            <button class="button secondary small" :disabled="Boolean(generating) || busy" @click="create('weekly')">{{ generating === 'weekly' ? '生成中…' : '生成项目周报' }}</button>
          </template>
          <RouterLink class="button primary small" :to="continuation">继续上次工作</RouterLink>
        </div>
      </div>
    </template>
  </section>
</template>

<style scoped>
.project-space { display:grid; gap:12px; padding:16px 20px; border-bottom:1px solid var(--line); min-width:0; }
.project-space header,.space-next,.space-actions,.space-links,.space-links span,.space-issues { display:flex; gap:8px; align-items:center; flex-wrap:wrap; }
.project-space header,.space-next { justify-content:space-between; gap:12px; }
.project-space h3 { margin:0; font-size:14px; overflow-wrap:anywhere; }
.project-space small { color:var(--muted); font-size:11px; font-weight:400; }
.project-space a { text-decoration:none; }
.space-stats { display:grid; gap:8px; grid-template-columns:repeat(auto-fit,minmax(min(155px,100%),1fr)); }
.space-stats a { display:grid; gap:6px; padding:12px; color:var(--text); background:var(--surface-2); border:1px solid var(--line); border-radius:9px; }
.space-stats a:hover { border-color:var(--primary); }
.space-stats b { font-size:18px; overflow-wrap:anywhere; line-height:1.25; }
.space-stats b.space-api { align-self:center; font-size:13px; }
.space-links,.space-links span { gap:8px 16px; }
.space-links a,.space-next>div:first-child a { color:var(--primary); font-size:12px; overflow-wrap:anywhere; }
.space-links a:hover,.space-issues a:hover,.space-next>div:first-child a:hover { text-decoration:underline; }
.space-next>div:first-child { display:grid; gap:4px; flex:1 1 220px; min-width:0; }
.space-next b,.space-next>div:first-child a { overflow:hidden; text-overflow:ellipsis; white-space:nowrap; }
.space-next b { font-size:13px; }
.space-issues:empty { display:none; }
.space-issues a,.space-issues button,.space-warning { color:var(--warning); font-size:12px; overflow-wrap:anywhere; text-align:left; }
</style>
