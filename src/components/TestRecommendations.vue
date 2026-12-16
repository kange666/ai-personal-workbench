<script setup lang="ts">
import { ref, watch } from "vue";
import type { TestRecommendation } from "../services/backend";

const props = defineProps<{ items: TestRecommendation[]; busy: boolean; running: boolean }>();
const selected = defineModel<string[]>({ required: true });
defineEmits<{ run: []; configure: [item: TestRecommendation] }>();
const limit = ref(8);
watch(() => props.items, () => { limit.value = 8; });
</script>

<template>
  <section class="panel test-recommendations">
    <header>
      <div>
        <b>根据 Git 变更推荐测试 · {{ items.length }} 项</b>
        <p>依据工作区与最近一次提交。批量操作只运行已选的本地检查或模拟接口测试。</p>
      </div>
      <button class="button primary small" :disabled="busy || !selected.length" @click="$emit('run')">
        {{ running ? '执行中…' : '执行已选 ' + selected.length + ' 项' }}
      </button>
    </header>
    <div class="suggested-tests">
      <article v-for="item in items.slice(0,limit)" :key="item.menuId">
        <header>
          <label>
            <input v-model="selected" type="checkbox" :value="item.menuId" :disabled="busy || !item.executable || item.recommendedMode === 'real'">
            <b>{{ item.menuName }}</b>
          </label>
          <button class="button secondary small" :disabled="busy" @click="$emit('configure',item)">配置</button>
        </header>
        <small>{{ !item.executable ? "不可执行" : item.recommendedMode === "mock" ? "模拟接口" : "源码检查" }} · {{ item.reason }}</small>
        <details>
          <summary>推荐依据 · {{ item.endpoints.length }} 个关联接口 · {{ item.scenarios.length }} 个场景</summary>
          <p v-for="match in item.evidence" :key="match.file">{{ match.origin }} · {{ match.reason }}<code>{{ match.file }}</code></p>
          <template v-if="item.endpoints.length">
            <b>按代码路径匹配，请核对请求方式和参数</b>
            <RouterLink v-for="endpoint in item.endpoints" :key="endpoint.id"
              :to="{path:'/api-docs',query:{source:endpoint.sourceId,endpoint:endpoint.id}}">
              {{ endpoint.method }} {{ endpoint.title }} · {{ endpoint.path }}<code>{{ endpoint.file }}</code>
            </RouterLink>
          </template>
          <p v-else>未匹配到本项目已同步的接口定义。</p>
          <ul v-if="item.scenarios.length"><li v-for="title in item.scenarios" :key="title">{{ title }}</li></ul>
        </details>
      </article>
    </div>
    <button v-if="items.length > limit" class="text-button" @click="limit+=16">查看更多推荐（剩余 {{ items.length - limit }} 项）</button>
  </section>
</template>

<style scoped>
.test-recommendations { padding:16px; margin-bottom:14px; }
.test-recommendations header,.test-recommendations label { display:flex; align-items:center; gap:10px; min-width:0; }
.test-recommendations header { justify-content:space-between; }
.test-recommendations header button { flex-shrink:0; }
.test-recommendations label input { width:16px; height:16px; accent-color:var(--primary); flex:none; }
.test-recommendations p,.test-recommendations small { margin:4px 0; color:var(--muted); }
.test-recommendations :is(p,details,small) { font-size:12px; line-height:1.65; }
.suggested-tests { display:grid; grid-template-columns:repeat(auto-fit,minmax(min(380px,100%),1fr)); align-items:start; gap:10px; margin-top:12px; }
.suggested-tests article { min-width:0; padding:12px; border-radius:9px; border:1px solid var(--line); background:var(--surface-2); overflow-wrap:anywhere; }
.suggested-tests small,.suggested-tests a,.suggested-tests code { display:block; }
.suggested-tests a,.suggested-tests summary { color:var(--primary); cursor:pointer; }
.suggested-tests a,.suggested-tests ul { margin:6px 0; }
.suggested-tests ul { padding-left:18px; }
.suggested-tests code { white-space:normal; color:var(--muted); }
</style>
