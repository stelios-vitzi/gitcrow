<script setup lang="ts">
import { invoke } from "@tauri-apps/api/core";
import { ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { appModal, dismissPreferencesModal } from "../stores/appModal";
import { loadCommitIdentityPreview } from "../stores/repoWorkspace";
import {
  addGitAccount,
  defaultHostForProvider,
  gitAccounts,
  loadUserProfile,
  persistGitAccounts,
  persistUserProfile,
  removeGitAccount,
  userProfile,
} from "../stores/userProfile";
import type { GitHostAccount } from "../stores/userProfile";
import ThemeToggle from "./ThemeToggle.vue";

const { t } = useI18n();
const version = ref<string>("");
const saving = ref(false);

async function loadVersion() {
  try {
    version.value = await invoke<string>("get_app_version");
  } catch {
    version.value = "—";
  }
}

function onProviderChange(acc: GitHostAccount) {
  acc.host = defaultHostForProvider(acc.provider);
}

watch(
  () => appModal.value.kind,
  (kind) => {
    if (kind === "preferences") {
      void loadVersion();
      void loadUserProfile();
    }
  },
  { immediate: true },
);

function cancel() {
  dismissPreferencesModal();
}

async function save() {
  saving.value = true;
  try {
    await persistUserProfile();
    await persistGitAccounts();
    await loadCommitIdentityPreview();
    dismissPreferencesModal();
  } finally {
    saving.value = false;
  }
}
</script>

<template>
  <div>
    <h2 class="text-base font-semibold text-zinc-900 dark:text-neutral-100">
      {{ t("prefs.title") }}
    </h2>

    <div class="mt-6 space-y-6">
      <div>
        <p class="text-[11px] font-medium uppercase tracking-wide text-neutral-500">
          {{ t("prefs.appearance") }}
        </p>
        <div class="mt-2 flex items-center justify-between gap-3">
          <span class="text-sm text-zinc-700 dark:text-neutral-300">{{ t("theme.toggle") }}</span>
          <ThemeToggle />
        </div>
      </div>

      <div class="border-t border-zinc-200 pt-4 dark:border-white/10">
        <p class="text-[11px] font-medium uppercase tracking-wide text-neutral-500">
          {{ t("prefs.hostedAccounts") }}
        </p>
        <p class="mt-1 text-xs leading-relaxed text-neutral-500">{{ t("prefs.hostedAccountsHint") }}</p>
        <p class="mt-1 text-[11px] text-neutral-400">{{ t("prefs.hostedAccountsOrderHint") }}</p>

        <div
          v-if="!gitAccounts.length"
          class="mt-3 rounded-lg border border-dashed border-zinc-300 bg-zinc-50 px-3 py-3 text-xs text-neutral-600 dark:border-white/15 dark:bg-white/5 dark:text-neutral-400"
        >
          {{ t("prefs.hostedAccountsEmpty") }}
        </div>

        <ul class="mt-3 space-y-4">
          <li
            v-for="(acc, index) in gitAccounts"
            :key="acc.id"
            class="rounded-lg border border-zinc-200 p-3 dark:border-white/10"
          >
            <div class="grid gap-2 sm:grid-cols-2">
              <div>
                <label class="text-[10px] font-medium uppercase text-neutral-500">{{ t("prefs.accountProvider") }}</label>
                <select
                  v-model="acc.provider"
                  class="input-app mt-0.5 w-full text-sm"
                  @change="onProviderChange(acc)"
                >
                  <option value="github">{{ t("prefs.accountProvider.github") }}</option>
                  <option value="gitlab">{{ t("prefs.accountProvider.gitlab") }}</option>
                  <option value="bitbucket">{{ t("prefs.accountProvider.bitbucket") }}</option>
                  <option value="other">{{ t("prefs.accountProvider.other") }}</option>
                </select>
              </div>
              <div>
                <label class="text-[10px] font-medium uppercase text-neutral-500">{{ t("prefs.accountHost") }}</label>
                <input
                  v-model="acc.host"
                  type="text"
                  class="input-app mt-0.5 w-full text-sm"
                  :placeholder="t('prefs.accountHostPlaceholder')"
                />
              </div>
              <div>
                <label class="text-[10px] font-medium uppercase text-neutral-500">{{ t("prefs.accountUsername") }}</label>
                <input v-model="acc.username" type="text" class="input-app mt-0.5 w-full text-sm" />
              </div>
              <div>
                <label class="text-[10px] font-medium uppercase text-neutral-500">{{ t("prefs.accountEmailOptional") }}</label>
                <input
                  :value="acc.email ?? ''"
                  type="email"
                  class="input-app mt-0.5 w-full text-sm"
                  :placeholder="t('prefs.accountEmailPlaceholder')"
                  @input="
                    acc.email =
                      ($event.target as HTMLInputElement).value.trim() || null
                  "
                />
              </div>
            </div>
            <div class="mt-2 flex justify-end">
              <button type="button" class="btn-secondary text-xs" @click="removeGitAccount(index)">
                {{ t("prefs.removeAccount") }}
              </button>
            </div>
          </li>
        </ul>
        <button type="button" class="btn-secondary mt-3 text-xs" @click="addGitAccount">
          {{ t("prefs.addAccount") }}
        </button>
      </div>

      <div class="border-t border-zinc-200 pt-4 dark:border-white/10">
        <p class="text-[11px] font-medium uppercase tracking-wide text-neutral-500">
          {{ t("prefs.gitIdentity") }}
        </p>
        <p class="mt-1 text-xs leading-relaxed text-neutral-500">{{ t("prefs.gitIdentityHint") }}</p>
        <div class="mt-3 space-y-3">
          <div>
            <label class="block text-[11px] font-medium text-neutral-600 dark:text-neutral-400" for="pref-user-name">{{
              t("prefs.userName")
            }}</label>
            <input
              id="pref-user-name"
              v-model="userProfile.name"
              type="text"
              class="input-app mt-1 w-full"
              autocomplete="name"
              :placeholder="t('prefs.userNamePlaceholder')"
            />
          </div>
          <div>
            <label class="block text-[11px] font-medium text-neutral-600 dark:text-neutral-400" for="pref-user-email">{{
              t("prefs.userEmail")
            }}</label>
            <input
              id="pref-user-email"
              v-model="userProfile.email"
              type="email"
              class="input-app mt-1 w-full"
              autocomplete="email"
              :placeholder="t('prefs.userEmailPlaceholder')"
            />
          </div>
        </div>
      </div>

      <div class="border-t border-zinc-200 pt-4 dark:border-white/10">
        <p class="text-[11px] font-medium uppercase tracking-wide text-neutral-500">
          {{ t("prefs.sshSection") }}
        </p>
        <p class="mt-2 text-xs leading-relaxed text-neutral-600 dark:text-neutral-400">
          {{ t("prefs.sshBody") }}
        </p>
      </div>

      <div class="border-t border-zinc-200 pt-4 dark:border-white/10">
        <p class="text-[11px] font-medium uppercase tracking-wide text-neutral-500">
          {{ t("health.versionLabel") }}
        </p>
        <p class="mt-2 font-mono text-sm text-zinc-800 dark:text-neutral-200">{{ version }}</p>
      </div>
    </div>

    <div class="mt-6 flex justify-end gap-2">
      <button type="button" class="btn-secondary" :disabled="saving" @click="cancel">
        {{ t("common.cancel") }}
      </button>
      <button type="button" class="btn-primary" :disabled="saving" @click="save">
        {{ t("prefs.save") }}
      </button>
    </div>
  </div>
</template>
