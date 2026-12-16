import { mount, flushPromises } from "@vue/test-utils";
import { createRouter,createMemoryHistory } from "vue-router";
import { it, expect, vi, beforeEach } from "vitest";
import * as backend from "../services/backend";
import KnowledgeView from "./KnowledgeView.vue";

vi.mock("../services/backend");

const sample:backend.KnowledgeItem={id:"a",project:"旧目录",mappedProject:"甲",kind:"decision",title:"订单分页",content:"分页实现",tags:"标签",confirmed:true,createdAt:"",updatedAt:""};
beforeEach(()=>{
  vi.resetAllMocks();
  vi.mocked(backend.isTauriRuntime).mockReturnValue(true);
  vi.mocked(backend.listKnowledge).mockResolvedValue([
    sample,
    {...sample,id:"b",mappedProject:"乙",title:"退款接口"},
    {...sample,id:"auto:c",title:"自动分页",automatic:true,confirmed:false},
    {...sample,id:"d",title:"旧版接口",staleReason:"已超过 180 天未更新"},
  ]);
});

async function render() {
  const router=createRouter({history:createMemoryHistory(),routes:[{path:"/knowledge",component:KnowledgeView}]});
  await router.push("/knowledge?project=甲");
  const wrapper=mount(KnowledgeView,{global:{plugins:[router]}});
  await flushPromises();
  return {router,wrapper};
}

it("项目链接按映射定位，自动和过期条目可查，跳到其他项目时清除旧筛选",async()=>{
  const {router,wrapper}=await render();
  expect(wrapper.findAll(".knowledge-item")).toHaveLength(3);
  const status=(name:string)=>wrapper.findAll(".category-panel button").find(b=>b.text().includes(name))!;
  await status("可能过期").trigger("click");
  expect(wrapper.get(".knowledge-item").text()).toContain("180 天");
  await status("自动提炼").trigger("click");
  expect(wrapper.get(".knowledge-item").text()).toContain("自动分页");
  await wrapper.get(".knowledge-search input").setValue("其他文本");
  await router.push("/knowledge?item=b"); await flushPromises();
  expect(wrapper.get(".knowledge-item.highlighted").text()).toContain("退款接口");
  expect(wrapper.findAll(".knowledge-item")).toHaveLength(1);
  wrapper.unmount();
});

it("只有明确提问才请求 AI，项目切换丢弃旧回答，并标记离线摘录",async()=>{
  const {wrapper}=await render();
  let finish!:(answer:backend.KnowledgeAnswer)=>void;
  vi.mocked(backend.askKnowledge).mockImplementationOnce(()=>new Promise(resolve=>{finish=resolve;}));
  const input=wrapper.get(".knowledge-search input");
  await input.setValue("订单");
  expect(backend.askKnowledge).not.toHaveBeenCalled();
  await input.trigger("keyup.enter");
  expect(backend.askKnowledge).toHaveBeenCalledWith("订单","甲");
  await wrapper.get(".knowledge-search select").setValue("乙");
  finish({answer:"旧项目回答",sources:[]});
  await flushPromises();
  expect(wrapper.text()).not.toContain("旧项目回答");
  vi.mocked(backend.askKnowledge).mockResolvedValue({answer:"退款接口",sources:[],localReason:"本地知识摘录"});
  await input.setValue("退款");
  await input.trigger("keyup.enter"); await flushPromises();
  expect(wrapper.get(".knowledge-answer").text()).toContain("本地知识摘录");
  expect(backend.askKnowledge).toHaveBeenLastCalledWith("退款","乙");
  wrapper.unmount();
});

it("加载失败保留原因和重试，不能误报空数据",async()=>{
  vi.mocked(backend.listKnowledge).mockRejectedValueOnce(new Error("暂时被占用"));
  const {wrapper}=await render();
  expect(wrapper.text()).not.toContain("还没有可复用知识");
  await wrapper.get(".scan-message.error button").trigger("click");
  await flushPromises();
  expect(wrapper.get(".knowledge-item").text()).toContain("订单分页");
  wrapper.unmount();
});
