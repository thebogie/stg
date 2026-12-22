use yew::prelude::*;

/// User-facing copy for a failed load. Raw status stays in logs at the call site.
pub fn user_facing_load_error(resource: &str, raw: &str) -> String {
    let lower = raw.to_lowercase();
    if lower.contains("401")
        || lower.contains("403")
        || lower.contains("unauthorized")
        || lower.contains("session expired")
    {
        return "Please log in again, then retry.".to_string();
    }
    if lower.contains("network")
        || lower.contains("failed to fetch")
        || lower.contains("error sending request")
    {
        return format!("Could not reach the server to load {}. Try again.", resource);
    }
    format!("Could not load {}. Try again.", resource)
}

#[derive(Properties, PartialEq)]
pub struct LoadErrorProps {
    pub resource: AttrValue,
    pub detail: AttrValue,
    pub on_retry: Callback<()>,
}

#[function_component(LoadError)]
pub fn load_error(props: &LoadErrorProps) -> Html {
    let message = user_facing_load_error(&props.resource, &props.detail);
    let on_retry = {
        let on_retry = props.on_retry.clone();
        Callback::from(move |_| on_retry.emit(()))
    };

    html! {
        <div class="bg-red-50 border border-red-200 rounded-lg p-4 mb-6" role="alert">
            <h3 class="text-sm font-medium text-red-800">{format!("Could not load {}", props.resource)}</h3>
            <p class="mt-1 text-sm text-red-700">{message}</p>
            <button
                type="button"
                onclick={on_retry}
                class="stg-btn mt-3"
            >
                {"Retry"}
            </button>
        </div>
    }
}

#[derive(Properties, PartialEq)]
pub struct ListSkeletonProps {
    #[prop_or(6)]
    pub rows: usize,
}

#[function_component(ListSkeleton)]
pub fn list_skeleton(props: &ListSkeletonProps) -> Html {
    html! {
        <div class="stg-card p-4 space-y-3" aria-busy="true" aria-live="polite">
            <span class="sr-only">{"Loading"}</span>
            {for (0..props.rows).map(|i| {
                html! {
                    <div key={i} class="animate-pulse flex items-center gap-4">
                        <div class="h-4 bg-[#e4d9c5] rounded w-1/3"></div>
                        <div class="h-4 bg-paper rounded w-1/4"></div>
                        <div class="h-4 bg-paper rounded w-1/6 ml-auto"></div>
                    </div>
                }
            })}
        </div>
    }
}
