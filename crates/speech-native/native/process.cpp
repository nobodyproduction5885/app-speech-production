// Narrow application-owned worker lifetime boundary. Not a shell or generic runner.
#define WIN32_LEAN_AND_MEAN
#define NOMINMAX
#include <windows.h>
#include <algorithm>
#include <new>
#include <string>
#include <vector>

struct SpeechProcess { HANDLE process=nullptr, job=nullptr, input=nullptr, output=nullptr; };
static void close_handle(HANDLE& h) { if(h && h!=INVALID_HANDLE_VALUE) CloseHandle(h); h=nullptr; }
extern "C" void nw_process_free(SpeechProcess* p) {
    if(!p) return;
    if(p->job) TerminateJobObject(p->job,130);
    if(p->process) WaitForSingleObject(p->process,3000);
    close_handle(p->input);close_handle(p->output);close_handle(p->job);close_handle(p->process);delete p;
}
extern "C" int nw_process_start(const wchar_t* path,SpeechProcess** output) {
    if(!path||!output) return -1; *output=nullptr;
    auto p=new(std::nothrow) SpeechProcess(); if(!p) return -1;
    HANDLE childIn=nullptr,childOut=nullptr,childErr=INVALID_HANDLE_VALUE;
    SECURITY_ATTRIBUTES security{sizeof(SECURITY_ATTRIBUTES),nullptr,TRUE};
    PROCESS_INFORMATION process{};STARTUPINFOEXW startup{};startup.StartupInfo.cb=sizeof(startup);
    SIZE_T attributeSize=0;std::vector<unsigned char> attributes;
    auto fail=[&](){ if(process.hThread) CloseHandle(process.hThread);close_handle(childIn);close_handle(childOut);close_handle(childErr);if(startup.lpAttributeList) DeleteProcThreadAttributeList(startup.lpAttributeList);nw_process_free(p);return -1; };
    if(!CreatePipe(&childIn,&p->input,&security,65536)||!CreatePipe(&p->output,&childOut,&security,65536)) return fail();
    if(!SetHandleInformation(p->input,HANDLE_FLAG_INHERIT,0)||!SetHandleInformation(p->output,HANDLE_FLAG_INHERIT,0)) return fail();
    childErr=CreateFileW(L"NUL",GENERIC_WRITE,FILE_SHARE_READ|FILE_SHARE_WRITE,&security,OPEN_EXISTING,0,nullptr);
    if(childErr==INVALID_HANDLE_VALUE) return fail();
    p->job=CreateJobObjectW(nullptr,nullptr);if(!p->job) return fail();
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION limits{};
    limits.BasicLimitInformation.LimitFlags=JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
    if(!SetInformationJobObject(p->job,JobObjectExtendedLimitInformation,&limits,sizeof(limits))) return fail();
    InitializeProcThreadAttributeList(nullptr,1,0,&attributeSize);
    attributes.resize(attributeSize);startup.lpAttributeList=reinterpret_cast<LPPROC_THREAD_ATTRIBUTE_LIST>(attributes.data());
    if(!InitializeProcThreadAttributeList(startup.lpAttributeList,1,0,&attributeSize)) {startup.lpAttributeList=nullptr;return fail();}
    HANDLE inherit[]{childIn,childOut,childErr};
    if(!UpdateProcThreadAttribute(startup.lpAttributeList,0,PROC_THREAD_ATTRIBUTE_HANDLE_LIST,inherit,sizeof(inherit),nullptr,nullptr)) return fail();
    startup.StartupInfo.dwFlags=STARTF_USESTDHANDLES;startup.StartupInfo.hStdInput=childIn;startup.StartupInfo.hStdOutput=childOut;startup.StartupInfo.hStdError=childErr;
    // The executable path is code-owned; no user arguments or private text on the command line.
    std::wstring command=L"\""+std::wstring(path)+L"\"";
    if(!CreateProcessW(path,command.data(),nullptr,nullptr,TRUE,EXTENDED_STARTUPINFO_PRESENT|CREATE_SUSPENDED|CREATE_NO_WINDOW,nullptr,nullptr,&startup.StartupInfo,&process)) return fail();
    p->process=process.hProcess;
    // Never let the child execute before containment has been established.
    if(!AssignProcessToJobObject(p->job,p->process)) {TerminateProcess(p->process,1);return fail();}
    if(ResumeThread(process.hThread)==static_cast<DWORD>(-1)) return fail();
    CloseHandle(process.hThread);process.hThread=nullptr;
    close_handle(childIn);close_handle(childOut);close_handle(childErr);DeleteProcThreadAttributeList(startup.lpAttributeList);startup.lpAttributeList=nullptr;
    *output=p;return 0;
}
extern "C" int nw_process_write(SpeechProcess* p,const unsigned char* bytes,unsigned int size) {
    if(!p||!p->input||!bytes||size>32768) return -1;
    DWORD written=0;BOOL ok=WriteFile(p->input,bytes,size,&written,nullptr);close_handle(p->input);
    return ok&&written==size?0:-1;
}
extern "C" int nw_process_poll(SpeechProcess* p,unsigned char* bytes,unsigned int capacity,unsigned int* length,unsigned int* exitCode) {
    if(!p||!length||!exitCode) return -1;*length=0;
    DWORD available=0;
    if(PeekNamedPipe(p->output,nullptr,0,nullptr,&available,nullptr)&&available) {
        DWORD got=0;if(!ReadFile(p->output,bytes,std::min<DWORD>(available,capacity),&got,nullptr)) return -1;*length=got;
    }
    DWORD code=0;if(!GetExitCodeProcess(p->process,&code)) return -1;*exitCode=code;
    if(code!=STILL_ACTIVE&&*length==0) return 0;
    return 1;
}
extern "C" int nw_process_terminate(SpeechProcess* p) {
    if(!p||!p->job) return -1;
    if(!TerminateJobObject(p->job,130)) return -1;
    auto deadline=GetTickCount64()+5000;
    do {
        JOBOBJECT_BASIC_ACCOUNTING_INFORMATION info{};
        if(QueryInformationJobObject(p->job,JobObjectBasicAccountingInformation,&info,sizeof(info),nullptr)&&info.ActiveProcesses==0) return 0;
        Sleep(20);
    } while(GetTickCount64()<deadline);
    return -1;
}
