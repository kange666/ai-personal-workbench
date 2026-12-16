<script setup lang="ts">
import { ref } from "vue";
import { dashboardLabels,defaultDashboard,saveDashboard,type DashboardBlock } from "../utils/dashboardLayout";

const props=defineProps<{layout:DashboardBlock[]}>();
const emit=defineEmits<{close:[];save:[value:DashboardBlock[]]}>();
const draft=ref(props.layout.map(item=>({...item})));
const error=ref("");
function move(from:number,direction:number){
  const to=from+direction;
  if(to<0 || to>=draft.value.length) return;
  const [item]=draft.value.splice(from,1);
  draft.value.splice(to,0,item);
}
function apply(){
  try {
    saveDashboard(draft.value);
    emit("save",draft.value);
  }catch{error.value="本机偏好保存失败，原布局未更改。";}
}
</script>
<template>
  <div class="editor-backdrop" @click.self="emit('close')" @keydown.esc.stop="emit('close')">
    <aside class="task-editor layout-editor" role="dialog" aria-modal="true" aria-label="首页布局">
      <header><div><h2>首页布局</h2><p>仅调整本机显示和顺序，隐藏卡片不会删除数据。</p></div>
        <button class="icon-button" aria-label="取消调整" @click="emit('close')">×</button>
      </header>
      <div class="layout-items">
        <div v-for="(item,index) in draft" :key="item.key" :data-block="item.key">
          <label><input v-model="item.visible" type="checkbox">{{dashboardLabels[item.key]}}</label>
          <button class="icon-button" :aria-label="'上移'+dashboardLabels[item.key]" :disabled="index===0" @click="move(index,-1)">↑</button>
          <button class="icon-button" :aria-label="'下移'+dashboardLabels[item.key]" :disabled="index===draft.length-1" @click="move(index,1)">↓</button>
        </div>
      </div>
      <p v-if="error" role="alert">{{error}}</p>
      <footer><button class="button secondary" @click="draft=defaultDashboard()">恢复默认</button>
        <button class="button secondary" @click="emit('close')">取消</button>
        <button class="button primary" @click="apply">保存布局</button>
      </footer>
    </aside>
  </div>
</template>
<style scoped>
.layout-editor{display:flex;flex-direction:column;gap:14px;width:min(440px,100vw)}
.layout-items{min-height:0;flex:1;overflow:auto}
.layout-items>div{display:flex;gap:6px;align-items:center;padding:8px 0;border-bottom:1px solid var(--line)}
.layout-items label{display:flex;flex-direction:row;gap:10px;align-items:center;flex:1;cursor:pointer;margin:0}
.layout-items input[type=checkbox]{width:16px;height:16px;accent-color:var(--primary)}
.layout-items button:disabled{opacity:.35}
.layout-editor footer{display:flex;gap:8px;flex-wrap:wrap;justify-content:flex-end}
.layout-editor footer .button:first-child{margin-right:auto}
</style>
