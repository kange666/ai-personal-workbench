<script setup lang="ts">
import { nextTick, onBeforeUnmount, ref, watch } from "vue";
import { copyReason, publicError } from "../utils/feedback";

const props=defineProps<{
  error?:string;
  message?:string;
  retry?:()=>unknown;
  retryLabel?:string;
  busy?:boolean;
}>();
const emit=defineEmits<{ "update:error":[value:string]; "update:message":[value:string] }>();
const reason=ref("");
const copied=ref("");
const pending=ref(false);
let timer:number|undefined;
let alive=true;

watch(()=>props.error,value=>{
  if (value) {reason.value=publicError(value);copied.value="";}
},{immediate:true});
watch(()=>props.message,message=>{
  window.clearTimeout(timer);
  if (message) timer=window.setTimeout(()=>emit("update:message",""),8000);
},{immediate:true});
onBeforeUnmount(()=>{alive=false;window.clearTimeout(timer);});
function close(){
  if (reason.value){reason.value="";emit("update:error","");}
  else emit("update:message","");
}
async function retryRead(){
  if (pending.value || !props.retry) return;
  pending.value=true;
  reason.value="";
  emit("update:error","");
  await nextTick();
  try { await props.retry(); }
  catch (cause) { if (alive) {reason.value=publicError(String(cause));emit("update:error",reason.value);} }
  finally { pending.value=false; }
}
async function copy(){
  const current=reason.value;
  const result=await copyReason(current);
  if(current===reason.value) copied.value=result;
}
</script>

<template>
  <div v-if="reason || message" class="scan-message operation-notice" :class="{error:Boolean(reason)}" :role="reason ? 'alert' : 'status'">
    <span v-if="reason">{{reason}}</span>
    <span v-if="message && message!==reason">{{message}}</span>
    <div>
      <button v-if="reason && retry" class="text-button" :disabled="pending || busy" @click.stop="retryRead">{{retryLabel || '重试读取'}}</button>
      <button v-if="reason" class="text-button" @click.stop="copy">{{ copied || '复制原因' }}</button>
      <button class="text-button" @click.stop="close">关闭</button>
    </div>
  </div>
</template>
<style scoped>
.operation-notice{display:flex;gap:8px;align-items:center;flex-wrap:wrap;min-width:0}
.operation-notice>span{flex:1 1 260px;min-width:0;overflow-wrap:anywhere;white-space:pre-line;user-select:text}
.operation-notice>div{display:flex;align-items:center;gap:12px;flex-wrap:wrap;margin-left:auto}
.operation-notice .text-button{font-size:inherit;color:inherit;text-decoration:underline;text-underline-offset:3px}
</style>
