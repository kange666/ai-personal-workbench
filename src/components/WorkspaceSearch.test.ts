import {flushPromises,mount} from "@vue/test-utils";
import {createRouter,createMemoryHistory} from "vue-router";
import {createPinia} from "pinia";
import {it,expect,vi,beforeEach,afterEach} from "vitest";
import * as backend from "../services/backend";
import WorkspaceSearch from "./WorkspaceSearch.vue";
vi.mock("../services/backend");

beforeEach(()=>{
  vi.resetAllMocks();
  vi.mocked(backend.isTauriRuntime).mockReturnValue(true);
  vi.mocked(backend.backgroundRequest).mockImplementation(task=>task());
  vi.useFakeTimers();
});
afterEach(()=>vi.useRealTimers());

function record(index:number):backend.WorkspaceSearchResult{
  return {id:String(index),kind:"接口",title:"接口 "+index,subtitle:"订单查询",route:"/api-docs?endpoint="+index};
}
async function render(){
  const router=createRouter({history:createMemoryHistory(),routes:[{path:"/:any(.*)",component:{template:"<div/>"}}]});
  await router.push("/");
  const wrapper=mount(WorkspaceSearch,{props:{open:true},global:{plugins:[createPinia(),router]}});
  return {wrapper,router};
}

it("搜索全部接口可以继续加载，第 51 条只出现一次并能直接定位",async()=>{
  const {router,wrapper}=await render();
  const rows=Array.from({length:51},(_,i)=>record(i+1));
  vi.mocked(backend.searchWorkspace).mockResolvedValueOnce(rows).mockResolvedValueOnce([record(51),record(52)]);
  await wrapper.get("select").setValue("接口");
  await wrapper.get("input").setValue("订单 userId");
  await vi.advanceTimersByTimeAsync(280);await flushPromises();
  expect(backend.searchWorkspace).toHaveBeenCalledWith("订单 userId","接口",0);
  expect(wrapper.findAll(".workspace-search-results button:not(.search-next)")).toHaveLength(50);
  await wrapper.get(".search-next").trigger("click");await flushPromises();
  expect(backend.searchWorkspace).toHaveBeenLastCalledWith("订单 userId","接口",50);
  const buttons=wrapper.findAll(".workspace-search-results button");
  expect(buttons).toHaveLength(52);
  await buttons[50].trigger("click");await flushPromises();
  expect(router.currentRoute.value.query.endpoint).toBe("51");
  expect(wrapper.emitted("close")).toHaveLength(1);
  wrapper.unmount();
});

it("连续输入只采用最后一次的结果，旧错误不会污染新列表",async()=>{
  const {wrapper}=await render();
  let reject!:(cause:Error)=>void;
  vi.mocked(backend.searchWorkspace).mockImplementationOnce(()=>new Promise((_,fail)=>{reject=fail;})).mockResolvedValueOnce([record(7)]);
  await wrapper.get("input").setValue("首轮"); await vi.advanceTimersByTimeAsync(280);
  await wrapper.get("input").setValue("第二轮");await vi.advanceTimersByTimeAsync(280);
  reject(new Error("旧请求失败"));await flushPromises();
  expect(wrapper.text()).not.toContain("旧请求失败");
  expect(wrapper.text()).toContain("接口 7");
  wrapper.unmount();
});
