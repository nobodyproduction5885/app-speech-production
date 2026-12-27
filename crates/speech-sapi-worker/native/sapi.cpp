// Maintained native file-synthesis adapter. No private application code is imported.
#define WIN32_LEAN_AND_MEAN
#define NOMINMAX
#include <windows.h>
#include <sapi.h>
#include <string>
#include <vector>
#include <cstdlib>
#include <cwchar>
#include <cstring>

template<class T> struct Com {
    T* p=nullptr;
    ~Com(){if(p)p->Release();}
    T** put(){return &p;}
    T* operator->(){return p;}
};
struct Apartment {HRESULT result;Apartment():result(CoInitializeEx(nullptr,COINIT_APARTMENTTHREADED)){}~Apartment(){if(SUCCEEDED(result))CoUninitialize();}};
static std::string utf8(const wchar_t* x){if(!x)return {};int n=WideCharToMultiByte(CP_UTF8,WC_ERR_INVALID_CHARS,x,-1,nullptr,0,nullptr,nullptr);if(n<=0)return {};std::string r(n,'\0');WideCharToMultiByte(CP_UTF8,WC_ERR_INVALID_CHARS,x,-1,r.data(),n,nullptr,nullptr);r.pop_back();return r;}
static std::wstring wide(const char* x){if(!x)return {};int n=MultiByteToWideChar(CP_UTF8,MB_ERR_INVALID_CHARS,x,-1,nullptr,0);if(n<=0)return {};std::wstring r(n,L'\0');MultiByteToWideChar(CP_UTF8,MB_ERR_INVALID_CHARS,x,-1,r.data(),n);r.pop_back();return r;}
static std::string quoted(const std::string& v){std::string r="\"";const char* hex="0123456789abcdef";for(unsigned char c:v){if(c=='\\'||c=='\"'){r+='\\';r+=c;}else if(c<32){r+="\\u00";r+=hex[c>>4];r+=hex[c&15];}else r+=c;}return r+'\"';}
static HRESULT inventory(ISpObjectTokenCategory** category,IEnumSpObjectTokens** tokens){
    HRESULT hr=CoCreateInstance(CLSID_SpObjectTokenCategory,nullptr,CLSCTX_INPROC_SERVER,IID_ISpObjectTokenCategory,reinterpret_cast<void**>(category));
    if(FAILED(hr))return hr;hr=(*category)->SetId(SPCAT_VOICES,FALSE);if(FAILED(hr))return hr;return (*category)->EnumTokens(nullptr,nullptr,tokens);
}
extern "C" void nw_sapi_free(char* x){std::free(x);}
extern "C" int nw_sapi_voices(char** output){
    if(!output)return 1;*output=nullptr;Apartment apartment;if(FAILED(apartment.result))return 2;
    Com<ISpObjectTokenCategory> category;Com<IEnumSpObjectTokens> tokens;
    if(FAILED(inventory(category.put(),tokens.put())))return 2;
    std::string result="[";bool first=true;ULONG count=0;tokens->GetCount(&count);if(count>256)return 3;
    for(ULONG i=0;i<count;++i){Com<ISpObjectToken> token;if(FAILED(tokens->Item(i,token.put())))return 2;
        wchar_t* id=nullptr;wchar_t* label=nullptr;wchar_t* lang=nullptr;
        if(FAILED(token->GetId(&id)))return 2;token->GetStringValue(nullptr,&label);
        Com<ISpDataKey> attrs;if(SUCCEEDED(token->OpenKey(L"Attributes",attrs.put())))attrs->GetStringValue(L"Language",&lang);
        wchar_t locale[LOCALE_NAME_MAX_LENGTH]{};if(lang)LCIDToLocaleName(static_cast<LCID>(std::wcstoul(lang,nullptr,16)),locale,LOCALE_NAME_MAX_LENGTH,0);
        if(!first)result+=",";first=false;
        result+="{\"native_id\":"+quoted(utf8(id))+",\"label\":"+quoted(utf8(label))+",\"language\":"+quoted(locale[0]?utf8(locale):"und")+"}";
        CoTaskMemFree(id);CoTaskMemFree(label);CoTaskMemFree(lang);
    }
    result+="]";*output=static_cast<char*>(std::malloc(result.size()+1));if(!*output)return 2;std::memcpy(*output,result.c_str(),result.size()+1);return 0;
}
extern "C" int nw_sapi_render(const char* voiceId,const char* text,const char* destination,const char* cancelPath,int rate,unsigned short volume,unsigned int timeout){
    auto selected=wide(voiceId);auto spoken=wide(text);auto path=wide(destination);auto cancel=wide(cancelPath);
    if(selected.empty()||spoken.empty()||path.empty()||rate< -10||rate>10||volume<1||volume>100)return 1;
    if(GetFileAttributesW(path.c_str())!=INVALID_FILE_ATTRIBUTES)return 7;
    Apartment apartment;if(FAILED(apartment.result))return 2;
    Com<ISpObjectTokenCategory> category;Com<IEnumSpObjectTokens> tokens;
    if(FAILED(inventory(category.put(),tokens.put())))return 2;
    Com<ISpObjectToken> match;ULONG count=0;tokens->GetCount(&count);if(count>256)return 3;
    for(ULONG i=0;i<count;++i){Com<ISpObjectToken> token;if(FAILED(tokens->Item(i,token.put())))return 2;wchar_t* id=nullptr;
        if(FAILED(token->GetId(&id)))return 2;bool same=(id&&selected==id);CoTaskMemFree(id);
        if(same){match.p=token.p;token.p=nullptr;break;}
    }
    if(!match.p)return 4; // Critical: NEVER use the system default on a missing match.
    Com<ISpVoice> voice;if(FAILED(CoCreateInstance(CLSID_SpVoice,nullptr,CLSCTX_INPROC_SERVER,IID_ISpVoice,reinterpret_cast<void**>(voice.put()))))return 2;
    if(FAILED(voice->SetVoice(match.p)))return 4;
    Com<ISpObjectToken> actual;if(FAILED(voice->GetVoice(actual.put())))return 4;
    wchar_t* actualId=nullptr;if(FAILED(actual->GetId(&actualId)))return 4;bool exact=(actualId&&selected==actualId);CoTaskMemFree(actualId);if(!exact)return 4;
    if(FAILED(voice->SetRate(rate))||FAILED(voice->SetVolume(volume)))return 3;
    long actualRate=0;unsigned short actualVolume=0;if(FAILED(voice->GetRate(&actualRate))||FAILED(voice->GetVolume(&actualVolume))||actualRate!=rate||actualVolume!=volume)return 3;
    Com<ISpStream> stream;if(FAILED(CoCreateInstance(CLSID_SpStream,nullptr,CLSCTX_INPROC_SERVER,IID_ISpStream,reinterpret_cast<void**>(stream.put()))))return 2;
    WAVEFORMATEX format{};format.wFormatTag=WAVE_FORMAT_PCM;format.nChannels=1;format.nSamplesPerSec=48000;format.wBitsPerSample=16;format.nBlockAlign=2;format.nAvgBytesPerSec=96000;
    if(FAILED(stream->BindToFile(path.c_str(),SPFM_CREATE_ALWAYS,&SPDFID_WaveFormatEx,&format,0)))return 7;
    if(FAILED(voice->SetOutput(stream.p,FALSE)))return 7;
    if(FAILED(voice->Speak(spoken.c_str(),SPF_ASYNC|SPF_IS_NOT_XML,nullptr)))return 2;
    auto deadline=GetTickCount64()+static_cast<ULONGLONG>(timeout)*1000;
    while(true){
        if(!cancel.empty()&&GetFileAttributesW(cancel.c_str())!=INVALID_FILE_ATTRIBUTES){voice->Speak(L"",SPF_PURGEBEFORESPEAK|SPF_IS_NOT_XML,nullptr);stream->Close();return 5;}
        if(GetTickCount64()>deadline){voice->Speak(L"",SPF_PURGEBEFORESPEAK|SPF_IS_NOT_XML,nullptr);stream->Close();return 6;}
        HRESULT wait=voice->WaitUntilDone(50);if(wait==S_OK)break;if(FAILED(wait))return 2;
    }
    if(FAILED(stream->Close()))return 7;return 0;
}
