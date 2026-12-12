import catalog from "./marketplace.json";

// ─── Types ───────────────────────────────────────────────────────────────────

export interface OfficialPublisher {
  name: string;
  slug: string; // GitHub org name
  totalSkills: number;
  repos: OfficialRepo[];
}

export interface OfficialRepo {
  fullName: string; // "owner/repo"
  url: string;
  skillCount: number;
  description?: string;
}

export type SkillTag =
  | "frontend"
  | "backend"
  | "ecommerce"
  | "app"
  | "devops"
  | "ai-ml"
  | "database"
  | "security"
  | "testing"
  | "docs";

export interface RecommendedSkill {
  name: string;
  description: string;
  publisher: string;
  repoFullName: string;
  tags: SkillTag[];
  downloadUrl: string;
}

// ─── Tag Labels ──────────────────────────────────────────────────────────────

export const TAG_LABELS: Record<SkillTag, { zh: string; en: string }> = {
  frontend: { zh: "前端开发", en: "Frontend" },
  backend: { zh: "后端开发", en: "Backend" },
  ecommerce: { zh: "电商", en: "E-commerce" },
  app: { zh: "App 开发", en: "App Dev" },
  devops: { zh: "DevOps", en: "DevOps" },
  "ai-ml": { zh: "AI/ML", en: "AI/ML" },
  database: { zh: "数据库", en: "Database" },
  security: { zh: "安全", en: "Security" },
  testing: { zh: "测试/监控", en: "Testing" },
  docs: { zh: "文档/设计", en: "Docs/Design" },
};

// ─── Official Publishers (from skills.sh/official, sorted by totalSkills) ────

export const OFFICIAL_PUBLISHERS: OfficialPublisher[] = catalog.publishers;

// ─── Recommended Skills (curated, with tags) ─────────────────────────────────

export const RECOMMENDED_SKILLS = catalog.recommended as RecommendedSkill[];

// ─── All Tags ────────────────────────────────────────────────────────────────

export const ALL_TAGS: SkillTag[] = [
  "frontend",
  "backend",
  "ecommerce",
  "app",
  "devops",
  "ai-ml",
  "database",
  "security",
  "testing",
  "docs",
];
