use crate::creds::SavedLogin;
use serde_json::json;

const GUARD: &str = "window.top!==window.self||location.protocol!=='https:'||!['www.roblox.com','roblox.com'].includes(location.hostname)||location.port&&location.port!=='443'||location.pathname.replace(/\\/$/,'').toLowerCase()!=='/login'";

pub fn login_page(uri: &str) -> bool {
    url::Url::parse(uri).is_ok_and(|u| {
        u.scheme() == "https"
            && u.port().is_none()
            && matches!(u.host_str(), Some("www.roblox.com" | "roblox.com"))
            && u.path()
                .trim_end_matches('/')
                .eq_ignore_ascii_case("/login")
    })
}

pub fn signed_in_landing(uri: &str) -> bool {
    url::Url::parse(uri).is_ok_and(|u| {
        u.scheme() == "https"
            && u.host_str() == Some("www.roblox.com")
            && u.port().is_none()
            && u.path().trim_end_matches('/') == "/home"
    })
}

fn saved(login: &SavedLogin) -> String {
    json!({ "username": login.username, "password": login.password }).to_string()
}

pub fn fill_script(login: &SavedLogin) -> String {
    format!(
        "(()=>{{if({GUARD})return {{filled:false,reason:'wrong-page'}};\
const u=document.getElementById('login-username'),p=document.getElementById('login-password');\
if(document.readyState==='loading')return {{filled:false,reason:'not-ready'}};\
if(!u||!p||u.tagName!=='INPUT'||p.tagName!=='INPUT'||p.type!=='password')return {{filled:false,reason:'not-ready'}};\
const saved={};\
const setter=Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value').set;\
for(const [el,value] of [[u,saved.username],[p,saved.password]]){{setter.call(el,value);el.dispatchEvent(new Event('input',{{bubbles:true}}));el.dispatchEvent(new Event('change',{{bubbles:true}}));}}\
return {{filled:true}};}})()",
        saved(login)
    )
}

pub fn submit_script(login: &SavedLogin) -> String {
    format!(
        "(()=>{{if({GUARD})return false;\
const saved={},u=document.getElementById('login-username'),p=document.getElementById('login-password'),button=document.getElementById('login-button');\
if(!u||!p||p.type!=='password'||u.value!==saved.username||p.value!==saved.password||!button||button.disabled)return false;\
button.click();return true;}})()",
        saved(login)
    )
}
