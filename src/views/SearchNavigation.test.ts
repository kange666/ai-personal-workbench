import { flushPromises,mount } from "@vue/test-utils";
import {createRouter,createMemoryHistory} from "vue-router";
import {createPinia} from "pinia";
import {it,vi,expect,beforeEach} from "vitest";
import * as backend from "../services/backend";
import CalendarView from "./CalendarView.vue";
import ContentView from "./ContentView.vue";

vi.mock("../services/backend");
beforeEach(()=>{
  vi.resetAllMocks();
  vi.mocked(backend.isTauriRuntime).mockReturnValue(true);
});

it("同页搜索结果更换日期和类型，定位原候选，不生成新内容",async()=>{
  const router=createRouter({history:createMemoryHistory(),routes:[{path:"/content",component:ContentView}]});
  await router.push("/content?idea=a&date=2026-02-03&type=tech");
  vi.mocked(backend.listContentIdeas).mockImplementation(async (date,type)=>[
    {id:"unrelated",title:"其他",contentType:type,ideaDate:date},
    {id:type==="tech"?"a":"b",title:"第 "+date+" 条",contentType:type,ideaDate:date}
  ] as backend.ContentIdea[]);
  const wrapper=mount(ContentView,{global:{plugins:[router]}});
  await flushPromises();
  expect(wrapper.get(".content-detail h2").text()).toContain("2026-02-03");
  await router.push("/content?idea=b&date=2026-03-04&type=reasoning");
  await flushPromises();
  expect(wrapper.get(".content-detail h2").text()).toContain("2026-03-04");
  expect(backend.listContentIdeas).toHaveBeenLastCalledWith("2026-03-04","reasoning");
  expect(backend.generateDailyContent).not.toHaveBeenCalled();
  expect(backend.startContentVideoJob).not.toHaveBeenCalled();
  wrapper.unmount();
});

it("日历跨月打开指定日期只读该月覆盖的报告，迟到的旧月份不会覆盖新数据",async()=>{
  const router=createRouter({history:createMemoryHistory(),routes:[{path:"/calendar",component:CalendarView}]});
  await router.push("/calendar?date=2026-02-02");
  let done!:(value:backend.DailyActivity[])=>void;
  vi.mocked(backend.getDailyActivity).mockImplementationOnce(()=>new Promise(resolve=>{done=resolve;})).mockResolvedValueOnce([
    {date:"2026-03-08",workMinutes:120,conversationCount:1,totalTokens:0} as backend.DailyActivity,
  ]);
  vi.mocked(backend.listWorkSessions).mockResolvedValue([]);
  vi.mocked(backend.listReports).mockResolvedValue([]);
  const wrapper=mount(CalendarView,{global:{plugins:[createPinia(),router],stubs:{WorkTimeDrawer:true,TaskEditor:true,TasksView:true}}});
  await flushPromises();
  expect(backend.getDailyActivity).toHaveBeenCalledTimes(1);
  await router.push("/calendar?date=2026-03-08");
  await flushPromises();
  done([]);await flushPromises();
  expect(wrapper.get(".activity-drawer h2").text()).toContain("2026-03-08");
  expect(wrapper.get(".activity-drawer .activity-metrics").text()).toContain("2h");
  expect(backend.listReports).toHaveBeenLastCalledWith({startDate:expect.any(String),endDate:expect.any(String),project:""});
  wrapper.unmount();
});
