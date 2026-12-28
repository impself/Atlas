/**
 * 个人知识库新建笔记模板（B2.5）：模板仅填充初始 Markdown 正文，不写入额外元数据。
 */
export interface KbNoteTemplate {
  id: "blank" | "learning" | "source-reading" | "interview";
  label: string;
  description: string;
  defaultTitle: string;
  contentMd: string;
}

export const KB_NOTE_TEMPLATES: readonly KbNoteTemplate[] = [
  {
    id: "blank",
    label: "空白笔记",
    description: "从零开始自由记录",
    defaultTitle: "未命名笔记",
    contentMd: "",
  },
  {
    id: "learning",
    label: "技术学习",
    description: "核心概念、原理机制、示例与常见误区",
    defaultTitle: "技术学习笔记",
    contentMd: `## 核心概念

## 工作原理

## 代码示例

\`\`\`ts
\`\`\`

## 常见误区与边界

## 参考资料
`,
  },
  {
    id: "source-reading",
    label: "源码阅读",
    description: "入口定位、核心流程、关键数据结构与设计取舍",
    defaultTitle: "源码阅读笔记",
    contentMd: `## 阅读目标与版本

## 入口与目录结构

## 核心流程

## 关键数据结构

## 设计取舍与启发
`,
  },
  {
    id: "interview",
    label: "面试知识",
    description: "核心结论、原理展开、追问清单与实战关联",
    defaultTitle: "面试知识专题",
    contentMd: `## 一句话结论

## 原理展开

## 高频追问

### 追问 1

### 追问 2

## 对比与选型

## 项目实战关联
`,
  },
];
